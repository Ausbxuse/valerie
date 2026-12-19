//! Sync with devices over HTTP against a temporary vault: a note sent and a removal into the
//! trash and back, the change stream and `/wait` waking on a write, the batch committed as the
//! device's, and the app release handed out.

mod common;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{Duration, Instant};

use common::{http, Vault};
use valerie_proto::sync::{ClientFile, Release, Restored, Stamp, SyncRequest, SyncResponse};
use valerie_proto::sync::{TrashList, TrashName, Waited};
use valerie_proto::{routes, Event};
use valerie_server::vault::sync::paths::hash;

/// The updates folder every test's server reads (one per test binary).
fn updates() -> &'static Path {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("valerie-updates-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("valkrie-42.apk"), b"PK apk").unwrap();
        let latest = r#"{"versionCode":42,"versionName":"0.42","size":6,"sha256":"x","file":"valkrie-42.apk"}"#;
        std::fs::write(dir.join("latest.json"), latest).unwrap();
        std::env::set_var("VALERIE_UPDATES", &dir);
        dir
    })
}

fn serve(v: &Vault) -> String {
    updates();
    v.serve()
}

fn note(path: &str, base: Option<&str>, text: Option<&str>) -> ClientFile {
    ClientFile {
        path: path.into(),
        base: base.map(String::from),
        local: text.map(|t| hash(t.as_bytes())),
        content: text.map(String::from),
        ..ClientFile::default()
    }
}

fn sync(url: &str, files: Vec<ClientFile>) -> SyncResponse {
    let req = SyncRequest {
        device: Some("fold8".into()),
        files,
    };
    let mut answer = http()
        .post(format!("{url}{}", routes::SYNC))
        .send_json(&req)
        .unwrap();
    assert_eq!(answer.status().as_u16(), 200);
    answer.body_mut().read_json().unwrap()
}

#[test]
fn a_note_syncs_a_removal_is_trashed_and_restored() {
    let v = Vault::new("sync");
    let git = v.0.join(".vault.git");
    // Under git already: the server never makes the repository by itself.
    let made = std::process::Command::new("git")
        .args(["init", "-q", "--bare"])
        .arg(&git)
        .status();
    assert!(made.is_ok_and(|s| s.success()));
    let url = serve(&v);
    let log = || {
        let out = std::process::Command::new("git")
            .arg("--git-dir")
            .arg(&git)
            .args(["log", "--format=%an %s"])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    // The vault as it was is the first commit.
    let deadline = Instant::now() + Duration::from_secs(20);
    while log().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(100));
    }
    let r = sync(
        &url,
        vec![note("Notes/A.md", None, Some("from the phone\n"))],
    );
    assert_eq!(r.received, 1);
    assert_eq!(v.read("Notes/A.md"), "from the phone\n");
    let base = r.bases["Notes/A.md"].clone().unwrap();
    let r = sync(&url, vec![note("Notes/A.md", Some(&base), None)]);
    assert_eq!(r.bases["Notes/A.md"], None);
    let mut answer = http()
        .get(format!("{url}{}", routes::TRASH))
        .call()
        .unwrap();
    let list: TrashList = answer.body_mut().read_json().unwrap();
    assert_eq!(
        (list.items[0].name.as_str(), list.items[0].from.as_str()),
        ("A.md", "Notes/A.md")
    );
    let name = TrashName {
        name: "A.md".into(),
    };
    let mut answer = http()
        .post(format!("{url}/trash/restore"))
        .send_json(&name)
        .unwrap();
    let back: Restored = answer.body_mut().read_json().unwrap();
    assert_eq!(back.restored, "Notes/A.md");
    assert_eq!(v.read("Notes/A.md"), "from the phone\n");
    // Committed as the phone's, in one batch.
    let author = loop {
        let log = log();
        if log.contains("fold8") || Instant::now() > deadline + Duration::from_secs(20) {
            break log;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    assert!(
        author.lines().any(|l| l.starts_with("fold8 Notes/A.md")),
        "{author}"
    );
}

#[test]
fn the_stream_and_wait_wake_on_a_write() {
    let v = Vault::new("events");
    let url = serve(&v);
    let mut answer = http()
        .get(format!("{url}{}", routes::VAULT_STAMP))
        .call()
        .unwrap();
    let stamp: Stamp = answer.body_mut().read_json().unwrap();
    assert_eq!(stamp.app, 42);
    let wait = |since: &str| -> Waited {
        let url = format!("{url}{}?since={since}&seconds=8", routes::WAIT);
        http()
            .get(url)
            .call()
            .unwrap()
            .body_mut()
            .read_json()
            .unwrap()
    };
    let first = wait("");
    let stream = http()
        .get(format!("{url}{}", routes::EVENTS))
        .call()
        .unwrap();
    let mut events = BufReader::new(stream.into_body().into_reader())
        .lines()
        .map_while(Result::ok)
        .filter_map(|l| serde_json::from_str::<Event>(l.strip_prefix("data: ")?).ok());
    assert!(matches!(events.next(), Some(Event::Stamp(s)) if s == stamp));
    let root = v.root();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        std::fs::write(root.join("New.md"), "new\n").unwrap();
    });
    let sent = Instant::now();
    let woke = wait(&first.token);
    assert!(woke.token != first.token && sent.elapsed() < Duration::from_secs(5));
    match events.next() {
        Some(Event::Vault(c)) => assert!(c.paths == ["New.md"] && c.stamp == woke.vault, "{c:?}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_app_release_is_handed_out() {
    let v = Vault::new("app");
    let url = serve(&v);
    let mut answer = http()
        .get(format!("{url}{}", routes::APP_LATEST))
        .call()
        .unwrap();
    let release: Release = answer.body_mut().read_json().unwrap();
    assert_eq!(
        (release.version_code, release.version_name.as_str()),
        (42, "0.42")
    );
    let mut answer = http()
        .get(format!("{url}{}", routes::APP_APK))
        .call()
        .unwrap();
    assert_eq!(answer.body_mut().read_to_vec().unwrap(), b"PK apk");
    assert!(updates().join("latest.json").exists());
}
