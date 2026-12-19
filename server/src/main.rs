//! The desktop uses --local for a private child. A persistent server reads hosts.json
//! and accepts [IP:PORT], --clients IP,IP, --worker NAME=URL, --valkrie URL, --collect URL,
//! --tailnet, --tmux-socket PATH and --vault PATH.
mod options;

use std::net::SocketAddr;

use valerie_server::hosts::{self, Hosts};
use valerie_server::{home, router, serve, transfer, Config};

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("--local") {
        if std::env::args().len() != 2 {
            eprintln!("valerie-server: --local accepts no other options");
            std::process::exit(2);
        }
        return local().await;
    }
    network().await;
}

async fn network() {
    let name = hosts::hostname();
    let (opts, addr) = options::read(&name).unwrap_or_else(|why| {
        eprintln!("valerie-server: {why}");
        std::process::exit(2)
    });
    let home = home::dir();
    let config = Config {
        claude_dir: home.join(".claude"),
        tmux_socket: opts.tmux_socket,
        vault: opts.vault.unwrap_or_else(|| home.join("Valkrie")),
        data: home.join(".local/share/valerie"),
        clients: opts.server.clients,
    };
    let workers = opts
        .server
        .workers
        .into_iter()
        .map(|w| (w.name, w.url))
        .collect();
    let valkrie = opts.server.valkrie;
    if opts.server.tailnet {
        transfer::tailnet::use_it();
    }
    let collect = opts.server.collect;
    if let Some(hub) = collect {
        let inbox = transfer::collect::follow(hub, name.clone(), transfer::receive::downloads());
        tokio::spawn(inbox);
    }
    let app = serve(config, Hosts { name, workers }, valkrie);
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .unwrap_or_else(|e| {
            eprintln!("valerie-server: cannot listen on {addr}: {e}");
            std::process::exit(1)
        });
    eprintln!(
        "valerie-server on http://{}",
        listener.local_addr().expect("bound address")
    );
    listen(listener, app).await;
}

/// The launcher owns this process. A random path passed over a private pipe prevents other
/// local users and web pages from driving the agent API through an open loopback port.
async fn local() {
    use std::io::Read;
    let home = home::dir();
    let config = Config {
        claude_dir: home.join(".claude"),
        tmux_socket: None,
        vault: home.join("Valkrie"),
        data: home.join(".local/share/valerie/local"),
        clients: vec![[127, 0, 0, 1].into()],
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let mut secret = [0; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut secret))
        .expect("random key");
    let key: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
    // The socket is listening already. Let the window open while the initial scan runs.
    println!(
        "http://{}/{key}",
        listener.local_addr().expect("bound address")
    );
    let app = axum::Router::new().nest(&format!("/{key}"), router(config));
    listen(listener, app).await;
}

async fn listen(listener: tokio::net::TcpListener, app: axum::Router) {
    axum::serve(
        listener,
        app.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .await
    .expect("serve");
}
