//! Launching in-process against a private tmux server, with a fake `claude` first on PATH: like
//! Claude Code it writes its session file (whole, by a rename), after logging its arguments. No
//! real agent starts and the user's tmux is out of reach.

use std::io::BufRead;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use valerie_proto::launch::{Launch, Launched, Runtime};
use valerie_proto::routes;
use valerie_server::{router, Config};

// Like Claude Code, its arguments are known and its process final before its session file
// appears: the server may list it (and the test read the arguments) the moment the file lands,
// and an exec after it would empty `/proc/<pid>/environ` while the server reads it.
const CLAUDE: &str = r#"#!/usr/bin/env bash
printf '%s\n' "$@" > "$D/args-$$"
printf '{"pid":%s,"sessionId":"s9","cwd":"%s","name":"new","tmux":"main:@1.%s"}' $$ "$PWD" "$TMUX_PANE" > "$D/$$.tmp"
mv "$D/$$.tmp" "$D/sessions/$$.json"
sleep 600
"#;

struct Fake {
    dir: PathBuf,
    socket: String,
}

impl Fake {
    fn start() -> Fake {
        let dir = std::env::temp_dir().join(format!("valerie-launch-{}", std::process::id()));
        for d in ["sessions", "bin", "work/proj"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        let dir = dir.canonicalize().unwrap();
        let claude = dir.join("bin/claude");
        std::fs::write(&claude, CLAUDE).unwrap();
        Command::new("chmod")
            .arg("+x")
            .arg(&claude)
            .status()
            .unwrap();
        let socket = dir.join("tmux").display().to_string();
        let path = format!(
            "{}:{}",
            dir.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        // tmux looks a new window's command up on the PATH of the client that asks for it,
        // here the server under test: this process. The fake must come first, so no real
        // Claude Code can start.
        std::env::set_var("PATH", path);
        let found = Command::new("sh")
            .args(["-c", "command -v claude"])
            .output();
        let found = String::from_utf8(found.unwrap().stdout).unwrap();
        assert_eq!(
            found.trim(),
            claude.display().to_string(),
            "the fake claude is first"
        );
        let mut cmd = tmux_cmd(&socket, &["new-session", "-d", "-s", "other", "sleep 600"]);
        cmd.env("D", &dir).status().unwrap();
        Fake { dir, socket }
    }

    fn windows(&self) -> String {
        let out = tmux_cmd(&self.socket, &["list-windows", "-t", "=main", "-F", "#W"])
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        for s in ["=main", "=other"] {
            let _ = tmux_cmd(&self.socket, &["kill-session", "-t", s]).status();
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A bare tmux client of the private server: not the user's config, nor the outer TMUX.
fn tmux_cmd(socket: &str, args: &[&str]) -> Command {
    let mut cmd = Command::new("tmux");
    cmd.env_remove("TMUX")
        .args(["-f", "/dev/null", "-S", socket])
        .args(args);
    cmd
}

fn serve(config: Config) -> SocketAddr {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap()).unwrap();
            let app = router(config).into_make_service_with_connect_info::<SocketAddr>();
            axum::serve(listener, app).await.unwrap();
        });
    });
    rx.recv().unwrap()
}

/// Waits until the server watches the sessions folder (it starts watching just after it starts
/// serving): rewrites a session file for the "other" window's process until it is listed.
fn watching(url: &str, fake: &Fake) {
    let mut pane = tmux_cmd(
        &fake.socket,
        &["list-panes", "-t", "=other", "-F", "#{pane_pid}"],
    );
    let pid = String::from_utf8(pane.output().unwrap().stdout).unwrap();
    let file = fake.dir.join(format!("sessions/{}.json", pid.trim()));
    let session = format!(
        r#"{{"pid":{},"cwd":"/","name":"other","tmux":"other:@0.%0"}}"#,
        pid.trim()
    );
    for _ in 0..100 {
        std::fs::write(&file, &session).unwrap();
        let mut agents = ureq::get(format!("{url}{}", routes::AGENTS))
            .call()
            .unwrap();
        let reader = std::io::BufReader::new(agents.body_mut().as_reader());
        let first = reader
            .lines()
            .map_while(Result::ok)
            .find(|l| l.starts_with("data: "));
        if first.is_some_and(|l| l.contains("\"other\"")) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("the server never watched the sessions folder");
}

fn launch(url: &str, cwd: &str, prompt: &str) -> (u16, String) {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(40)));
    let http: ureq::Agent = config.http_status_as_error(false).build().into();
    let task = Launch {
        cwd: cwd.into(),
        runtime: Runtime::Claude,
        prompt: prompt.into(),
        resume: None,
    };
    let mut answer = http
        .post(format!("{url}{}", routes::LAUNCH))
        .send_json(&task)
        .unwrap();
    let body = answer.body_mut().read_to_string().unwrap();
    (answer.status().as_u16(), body)
}

#[test]
fn a_task_opens_a_window_in_main_and_comes_back_with_its_agent() {
    let fake = Fake::start();
    let config = Config {
        claude_dir: fake.dir.clone(),
        tmux_socket: Some(fake.socket.clone()),
        vault: fake.dir.join("vault"),
        data: fake.dir.join("data"),
        clients: vec![[127, 0, 0, 1].into()],
    };
    let url = format!("http://{}", serve(config));
    watching(&url, &fake);
    let proj = fake.dir.join("work/proj").display().to_string();

    let (status, body) = launch(&url, &proj, "fix the spring");
    assert_eq!(status, 200, "{body}");
    let first: Launched = serde_json::from_str(&body).unwrap();
    assert_eq!(first.window, "proj");
    let pid = first.pid.expect("the server lists the new agent");
    let args = std::fs::read_to_string(fake.dir.join(format!("args-{pid}"))).unwrap();
    assert_eq!(args, "--\nfix the spring\n");
    assert_eq!(fake.windows(), "proj\n", "a new session \"main\" holds it");

    let (status, body) = launch(&url, &format!("{proj}/"), "and the brake");
    assert_eq!(status, 200, "{body}");
    let second: Launched = serde_json::from_str(&body).unwrap();
    assert!(second.pid.is_some_and(|p| p != pid));
    assert_eq!(
        fake.windows(),
        "proj\nproj\n",
        "the next one is a window of it"
    );

    for (cwd, prompt) in [
        ("work/proj", "go"),
        (proj.as_str(), " "),
        ("/nowhere/x", "go"),
    ] {
        assert_eq!(launch(&url, cwd, prompt).0, 400, "{cwd:?} {prompt:?}");
    }
}
