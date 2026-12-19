//! A hub and a worker in-process, each with its own fake `~/.claude` and private tmux server
//! (one bash "agent" each, as in api.rs): the hub lists both machines' agents, passes a send to
//! the worker's agent, and shows the worker down once it goes away.

use std::io::{BufRead, BufReader, Read};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use valerie_proto::{routes, Event, Host};
use valerie_server::hosts::Hosts;
use valerie_server::{hosted, Config};

const AGENT: &str = r#"
printf '{"pid":%s,"sessionId":"s1","cwd":"/fake","name":"%s","tmux":"t:@0.%s"}' $$ "$N" "$TMUX_PANE" > "$D/sessions/$$.json"
while IFS= read -r l; do
  printf '{"type":"user","message":{"content":"%s"}}\n' "$l" >> "$D/projects/-fake/s1.jsonl"
done"#;

struct Fake {
    dir: PathBuf,
    socket: String,
}

impl Fake {
    fn start(name: &str) -> Fake {
        let dir = std::env::temp_dir().join(format!("valerie-hosts-{}-{name}", std::process::id()));
        std::fs::create_dir_all(dir.join("projects/-fake")).unwrap();
        std::fs::create_dir_all(dir.join("sessions")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let socket = dir.join("tmux").display().to_string();
        std::fs::write(dir.join("agent.sh"), AGENT).unwrap();
        let agent = format!("N={name} D={0} bash {0}/agent.sh", dir.display());
        tmux(&socket, &["new-session", "-d", "-s", "t", &agent]);
        Fake { dir, socket }
    }

    fn config(&self) -> Config {
        Config {
            claude_dir: self.dir.clone(),
            tmux_socket: Some(self.socket.clone()),
            vault: self.dir.join("vault"),
            data: self.dir.join("data"),
            clients: vec![[127, 0, 0, 1].into()],
        }
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        tmux(&self.socket, &["kill-session", "-t", "t"]);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn tmux(socket: &str, args: &[&str]) {
    let mut cmd = Command::new("tmux");
    cmd.env_remove("TMUX")
        .args(["-f", "/dev/null", "-S", socket])
        .args(args);
    cmd.output().unwrap();
}

/// Serves until the sender is dropped; then the runtime and every connection go with it.
fn serve(config: Config, hosts: Hosts) -> (String, std::sync::mpsc::Sender<()>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let (stop, stopped) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.spawn(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tx.send(listener.local_addr().unwrap()).unwrap();
            let app = hosted(config, hosts).into_make_service_with_connect_info::<SocketAddr>();
            axum::serve(listener, app).await.unwrap();
        });
        let _ = stopped.recv();
        runtime.shutdown_background();
    });
    (format!("http://{}", rx.recv().unwrap()), stop)
}

fn http() -> ureq::Agent {
    let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20)));
    config.http_status_as_error(false).build().into()
}

fn events(reader: impl Read) -> impl Iterator<Item = Event> {
    BufReader::new(reader)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(line.strip_prefix("data: ")?).ok())
}

fn host(name: &str, up: bool) -> Host {
    Host {
        name: name.into(),
        up,
    }
}

/// The worker agent's pid, once the hub lists both machines' agents.
fn worker_agent(list: &mut impl Iterator<Item = Event>) -> u32 {
    for event in list.by_ref() {
        let Event::Agents(agents) = event else {
            continue;
        };
        let hosts: Vec<_> = agents
            .iter()
            .map(|a| (a.host.as_str(), a.name.as_str()))
            .collect();
        if hosts == [("hub1", "h"), ("gpu-001", "w")] {
            return agents[1].pid;
        }
    }
    panic!("both machines' agents listed")
}

#[test]
fn the_hub_serves_its_workers_agents() {
    let worker_fake = Fake::start("w");
    let hub_fake = Fake::start("h");
    let worker = Hosts {
        name: "gpu-001".into(),
        workers: vec![],
    };
    let (worker_url, stop_worker) = serve(worker_fake.config(), worker);
    let hub = Hosts {
        name: "hub1".into(),
        workers: vec![("gpu-001".into(), worker_url)],
    };
    let (hub_url, _stop_hub) = serve(hub_fake.config(), hub);

    let mut list = http()
        .get(format!("{hub_url}{}", routes::AGENTS))
        .call()
        .unwrap();
    let mut list = events(list.body_mut().as_reader());
    let up = vec![host("hub1", true), host("gpu-001", true)];
    let pid = worker_agent(&mut list);

    let send = routes::on("gpu-001", &routes::send(pid));
    let sent = http()
        .post(format!("{hub_url}{send}"))
        .send_json(serde_json::json!({ "text": "hi worker" }))
        .unwrap();
    assert_eq!(sent.status().as_u16(), 204);
    let transcript = worker_fake.dir.join("projects/-fake/s1.jsonl");
    let logged = std::fs::read_to_string(transcript).unwrap();
    assert!(logged.contains("hi worker"), "{logged}");

    let stream = routes::on("gpu-001", &routes::stream(pid));
    let mut convo = http().get(format!("{hub_url}{stream}")).call().unwrap();
    let first = events(convo.body_mut().as_reader()).next();
    assert!(
        matches!(first, Some(Event::Reset(m)) if m.len() == 1),
        "a reset via the hub"
    );
    let here = http().get(format!("{hub_url}/hosts/hub1/projects")).call();
    assert_eq!(
        here.unwrap().status().as_u16(),
        200,
        "the hub's own name is served here"
    );
    let unknown = http().get(format!("{hub_url}/hosts/nowhere/agents")).call();
    assert_eq!(unknown.unwrap().status().as_u16(), 404);

    drop(stop_worker);
    let gone = list.find_map(|event| match event {
        Event::Hosts(hosts) if hosts != up => Some(hosts),
        _ => None,
    });
    assert_eq!(gone, Some(vec![host("hub1", true), host("gpu-001", false)]));
    let left = list.find_map(|event| match event {
        Event::Agents(agents) => Some(agents.len()),
        _ => None,
    });
    assert_eq!(left, Some(1), "only the hub's own agent");
}
