//! The phone's `/wait`: it wakes when an agent here starts asking, and carries valkrie-sync's own
//! token and held questions after its own. And the status report the phone's drawer reads: since
//! when each agent has been in its state.

mod common;

use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

use valerie_proto::sync::Waited;
use valerie_proto::{routes, Event};
use valerie_server::{serve, Config};

/// A stand-in valkrie-sync whose `/wait` answers at once with one token and one held question.
fn upstream() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for conn in listener.incoming().map_while(Result::ok) {
            let mut lines = BufReader::new(conn.try_clone().unwrap()).lines();
            while lines.next().is_some_and(|l| !l.unwrap().is_empty()) {}
            let body = r#"{"token":"abc123","vault":"x","app":1,"held":["ask:desk:7"]}"#;
            let head = format!("HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n", body.len());
            let _ = (&conn).write_all(format!("{head}{body}").as_bytes());
        }
    });
    format!("http://{addr}")
}

fn server(vault: &common::Vault, valkrie: Option<String>) -> String {
    std::fs::create_dir_all(vault.0.join("claude/sessions")).unwrap();
    let config = Config {
        claude_dir: vault.0.join("claude"),
        tmux_socket: Some("/nowhere".into()),
        vault: vault.root(),
        data: vault.0.join("data"),
        clients: vec![[127, 0, 0, 1].into()],
    };
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap()).unwrap();
            let app = serve(config, Default::default(), valkrie);
            let app = app.into_make_service_with_connect_info::<SocketAddr>();
            axum::serve(listener, app).await.unwrap();
        });
    });
    format!("http://{}", rx.recv().unwrap())
}

fn wait(url: &str, since: &str, seconds: u64) -> Waited {
    let url = format!("{url}{}?since={since}&seconds={seconds}", routes::WAIT);
    let mut answer = common::http().get(url).call().unwrap();
    answer.body_mut().read_json().unwrap()
}

/// An "agent" in the scoped tmux server (`/nowhere`): a sleeping process with its session file.
struct Agent(Child);

impl Agent {
    fn asking(sessions: &std::path::Path) -> Agent {
        let child = Command::new("sleep")
            .arg("30")
            .env("TMUX", "/nowhere,1,0")
            .spawn()
            .unwrap();
        let json = format!(
            r#"{{"pid":{},"cwd":"/fake","name":"fake","status":"waiting","statusUpdatedAt":1765000000000}}"#,
            child.id()
        );
        std::fs::write(sessions.join(format!("{}.json", child.id())), json).unwrap();
        Agent(child)
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn an_agent_starting_to_ask_wakes_the_wait() {
    let vault = common::Vault::new("wait-agents");
    let url = server(&vault, None);
    // (A change before the wait isn't news to it.)
    std::fs::write(vault.root().join("Old.md"), "old\n").unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let first = wait(&url, "", 1);
    assert!(
        first.token.ends_with('.') && first.held.is_empty(),
        "{first:?}"
    );
    let sessions = vault.0.join("claude/sessions");
    let asker = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        Agent::asking(&sessions)
    });
    let sent = Instant::now();
    let woke = wait(&url, &first.token, 8);
    let _agent = asker.join().unwrap();
    assert!(woke.token != first.token, "{woke:?}");
    assert!(
        sent.elapsed() < Duration::from_secs(5),
        "{:?}",
        sent.elapsed()
    );
    // Nothing more: the same token holds until the end.
    let sent = Instant::now();
    assert_eq!(wait(&url, &woke.token, 1).token, woke.token);
    assert!(sent.elapsed() >= Duration::from_millis(900));
}

#[test]
fn valkrie_syncs_token_and_held_questions_come_along() {
    let vault = common::Vault::new("wait-valkrie");
    let url = server(&vault, Some(upstream()));
    let w = wait(&url, "", 1);
    assert!(w.token.ends_with(".abc123"), "{w:?}");
    assert_eq!(w.held, ["ask:desk:7"]);
}

#[test]
fn the_status_report_says_since_when_each_agent_is_in_its_state() {
    let vault = common::Vault::new("wait-since");
    let url = server(&vault, None);
    let agent = Agent::asking(&vault.0.join("claude/sessions"));
    let pid = agent.0.id();
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        let answer = common::http()
            .get(format!("{url}{}", routes::STATUS))
            .call();
        let mut lines = BufReader::new(answer.unwrap().into_body().into_reader()).lines();
        let first = lines.find_map(|l| l.unwrap().strip_prefix("data:").map(str::to_owned));
        let Ok(Event::Status(report)) = serde_json::from_str(first.unwrap().trim()) else {
            panic!("a status report first");
        };
        if let Some(m) = report.meters.iter().find(|m| m.pid == pid) {
            assert_eq!(m.since, 1765000000000, "{m:?}");
            return;
        }
        assert!(Instant::now() < deadline, "never listed: {report:?}");
        std::thread::sleep(Duration::from_millis(300));
    }
}
