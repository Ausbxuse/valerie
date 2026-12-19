//! Past sessions over HTTP against a fake `~/.claude`: listed newest first with project, title
//! and first prompt, found by their words, previewed; the transcripts stay as they were. A hub
//! lists its workers' sessions with its own, each with its host, and previews them through them.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use valerie_proto::past::{Pasts, Preview};
use valerie_proto::{routes, Role};
use valerie_server::hosts::Hosts;
use valerie_server::{hosted, Config};

// Line shapes copied from real Claude Code transcripts (text scrubbed). Titles: the latest
// `ai-title` wins, and one the user named (`custom-title`) beats any `ai-title`.
const OLD: &str = r#"{"parentUuid":null,"isSidechain":false,"type":"user","message":{"role":"user","content":"<command-name>/clear</command-name>"},"uuid":"u1","timestamp":"2026-10-30T04:36:30.805Z","userType":"external","entrypoint":"cli","cwd":"/home/u/src/valerie","sessionId":"aa","version":"2.1.314","gitBranch":"HEAD"}
{"parentUuid":"u1","isSidechain":false,"promptId":"p1","type":"user","message":{"role":"user","content":"Why does idle still request frames?"},"uuid":"u2","timestamp":"2026-10-30T04:36:31.805Z","permissionMode":"auto","origin":{"kind":"human"},"userType":"external","entrypoint":"cli","cwd":"/home/u/src/valerie","sessionId":"aa","version":"2.1.314","gitBranch":"HEAD"}
{"type":"ai-title","aiTitle":"Idle frame requests","sessionId":"aa"}
{"parentUuid":"u2","isSidechain":false,"message":{"model":"claude-opus-5-5","id":"msg_1","type":"message","role":"assistant","content":[{"type":"text","text":"The drawer's spring never rests."}],"stop_reason":"end_turn"},"type":"assistant","uuid":"a1","timestamp":"2026-10-30T04:36:35.000Z","cwd":"/home/u/src/valerie","sessionId":"aa","version":"2.1.314"}
{"parentUuid":"a1","isSidechain":false,"message":{"model":"claude-opus-5-5","id":"msg_2","type":"message","role":"assistant","content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"},"caller":{"type":"direct"}}],"stop_reason":"tool_use"},"type":"assistant","uuid":"a2","timestamp":"2026-10-30T04:36:36.000Z","cwd":"/home/u/src/valerie","sessionId":"aa","version":"2.1.314"}
{"type":"ai-title","aiTitle":"Spring never settles","sessionId":"aa"}
"#;
const NEW: &str = r#"{"parentUuid":null,"isSidechain":false,"promptId":"p1","type":"user","message":{"role":"user","content":[{"type":"text","text":"Tidy the  todo list"}]},"uuid":"u1","timestamp":"2026-10-30T05:00:00.000Z","userType":"external","entrypoint":"cli","cwd":"/home/u/notes","sessionId":"bb","version":"2.1.314","gitBranch":"HEAD"}
{"type":"custom-title","customTitle":"Todo tidy","sessionId":"bb"}
{"parentUuid":"u1","isSidechain":false,"message":{"model":"claude-opus-5-5","id":"msg_1","type":"message","role":"assistant","content":[{"type":"text","text":"Done: three moved."}],"stop_reason":"end_turn"},"type":"assistant","uuid":"a1","timestamp":"2026-10-30T05:00:05.000Z","cwd":"/home/u/notes","sessionId":"bb","version":"2.1.314"}
{"type":"ai-title","aiTitle":"Todo list cleanup","sessionId":"bb"}
"#;

// A headless run (`claude -p`): never listed, though it is the newest and holds the words.
const HEADLESS: &str = r#"{"parentUuid":null,"isSidechain":false,"type":"user","message":{"role":"user","content":"Summarise the spring and the todo list"},"uuid":"u1","timestamp":"2026-10-30T06:00:00.000Z","userType":"external","entrypoint":"sdk-cli","cwd":"/home/u/notes","sessionId":"cc","version":"2.1.314"}
{"parentUuid":"u1","isSidechain":false,"message":{"model":"claude-opus-5-5","id":"msg_1","type":"message","role":"assistant","content":[{"type":"text","text":"Spring rests; three moved."}],"stop_reason":"end_turn"},"type":"assistant","uuid":"a1","timestamp":"2026-10-30T06:00:05.000Z","cwd":"/home/u/notes","sessionId":"cc","version":"2.1.314"}
"#;

fn home() -> PathBuf {
    home_named("one")
}

fn home_named(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("valerie-past-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let projects = dir.join("projects");
    std::fs::create_dir_all(projects.join("-home-u-src-valerie/aa/subagents")).unwrap();
    std::fs::create_dir_all(projects.join("-home-u-notes")).unwrap();
    std::fs::write(projects.join("-home-u-src-valerie/aa.jsonl"), OLD).unwrap();
    std::fs::write(
        projects.join("-home-u-src-valerie/aa/subagents/agent-1.jsonl"),
        NEW,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(projects.join("-home-u-notes/bb.jsonl"), NEW).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(projects.join("-home-u-notes/cc.jsonl"), HEADLESS).unwrap();
    dir
}

fn serve(claude: &Path) -> String {
    let name = String::from("here");
    serve_as(
        claude,
        Hosts {
            name,
            workers: Vec::new(),
        },
    )
}

fn serve_as(claude: &Path, hosts: Hosts) -> String {
    let config = Config {
        claude_dir: claude.to_path_buf(),
        tmux_socket: Some(claude.join("none").display().to_string()),
        vault: claude.join("vault"),
        data: claude.join("data"),
        clients: vec![[127, 0, 0, 1].into()],
    };
    let (tx, rx) = std::sync::mpsc::channel::<SocketAddr>();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap()).unwrap();
            let app = hosted(config, hosts).into_make_service_with_connect_info::<SocketAddr>();
            axum::serve(listener, app).await.unwrap();
        });
    });
    format!("http://{}", rx.recv().unwrap())
}

fn get(url: &str) -> (u16, String) {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10)));
    let http: ureq::Agent = config.http_status_as_error(false).build().into();
    let mut answer = http.get(url).call().unwrap();
    let body = answer.body_mut().read_to_string().unwrap();
    (answer.status().as_u16(), body)
}

fn list(url: &str, query: &str) -> Vec<(String, String, String, String, u32)> {
    let (status, body) = get(&format!("{url}{}?q={query}", routes::PAST));
    assert_eq!(status, 200, "{body}");
    let pasts: Pasts = serde_json::from_str(&body).unwrap();
    let row = |p: valerie_proto::past::Past| (p.session, p.cwd, p.title, p.prompt, p.messages);
    pasts.items.into_iter().map(row).collect()
}

#[test]
fn past_sessions_are_listed_found_and_previewed() {
    let dir = home();
    let before = std::fs::read_to_string(dir.join("projects/-home-u-src-valerie/aa.jsonl"));
    let url = serve(&dir);
    let s = String::from;
    let old = (
        s("aa"),
        s("/home/u/src/valerie"),
        s("Spring never settles"),
        s("Why does idle still request frames?"),
        4,
    );
    let new = (
        s("bb"),
        s("/home/u/notes"),
        s("Todo tidy"),
        s("Tidy the todo list"),
        2,
    );
    assert_eq!(list(&url, ""), [new.clone(), old.clone()]);
    assert_eq!(list(&url, "SPRING%20rests"), [old]);
    assert_eq!(list(&url, "spring%20moved"), []);
    assert_eq!(list(&url, "spring%20summarise"), []);

    let (status, body) = get(&format!("{url}/past/aa"));
    assert_eq!(status, 200, "{body}");
    let preview: Preview = serde_json::from_str(&body).unwrap();
    let said: Vec<(Role, &str)> = preview
        .messages
        .iter()
        .map(|m| (m.role, m.text.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            (Role::User, "Why does idle still request frames?"),
            (Role::Assistant, "The drawer's spring never rests."),
        ]
    );
    for unknown in ["zz", "..%2Faa", "agent-1"] {
        assert_eq!(get(&format!("{url}/past/{unknown}")).0, 404, "{unknown}");
    }
    let after = std::fs::read_to_string(dir.join("projects/-home-u-src-valerie/aa.jsonl"));
    assert_eq!(before.unwrap(), after.unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_hub_lists_and_previews_its_workers_sessions() {
    let (hub_dir, gpu_dir) = (home_named("hub"), home_named("gpu"));
    std::fs::remove_file(hub_dir.join("projects/-home-u-notes/bb.jsonl")).unwrap();
    std::fs::remove_file(gpu_dir.join("projects/-home-u-src-valerie/aa.jsonl")).unwrap();
    let gpu = serve_as(
        &gpu_dir,
        Hosts {
            name: "gpu-001.sjc".into(),
            workers: Vec::new(),
        },
    );
    let workers = vec![
        ("gpu-001".into(), gpu.clone()),
        ("gone".into(), "http://127.0.0.1:1".into()),
    ];
    let hub = serve_as(
        &hub_dir,
        Hosts {
            name: "hub1".into(),
            workers,
        },
    );
    let rows = |q: &str| {
        let (status, body) = get(&format!("{hub}{}?q={q}", routes::PAST));
        assert_eq!(status, 200, "{body}");
        let pasts: Pasts = serde_json::from_str(&body).unwrap();
        let row = |p: valerie_proto::past::Past| (p.host, p.session);
        pasts.items.into_iter().map(row).collect::<Vec<_>>()
    };
    let s = String::from;
    assert_eq!(rows(""), [(s("gpu-001"), s("bb")), (s("hub1"), s("aa"))]);
    assert_eq!(rows("three%20moved"), [(s("gpu-001"), s("bb"))]);
    assert_eq!(rows("drawer%27s"), [(s("hub1"), s("aa"))]);

    let (status, body) = get(&format!("{hub}/hosts/gpu-001/past/bb"));
    assert_eq!(status, 200, "{body}");
    let preview: Preview = serde_json::from_str(&body).unwrap();
    assert_eq!(preview.messages.last().unwrap().text, "Done: three moved.");
    assert_eq!(get(&format!("{hub}/hosts/hub1/past/aa")).0, 200);
    assert_eq!(get(&format!("{hub}/hosts/gpu-001/past/aa")).0, 404);
    std::fs::remove_dir_all(&hub_dir).unwrap();
    std::fs::remove_dir_all(&gpu_dir).unwrap();
}
