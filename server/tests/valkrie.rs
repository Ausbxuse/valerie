//! Routes the server doesn't serve go to valkrie-sync as they are; `/legacy/…` reaches its own.

mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::time::Duration;

use valerie_server::{serve, Config};

/// A stand-in valkrie-sync: answers each request with its request line and the forwarded-for
/// address; `/stream` answers with an event and then stays open.
fn upstream() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            let Ok(conn) = conn else { continue };
            std::thread::spawn(move || answer(conn));
        }
    });
    format!("http://{addr}")
}

fn answer(mut conn: TcpStream) {
    let mut reader = BufReader::new(conn.try_clone().unwrap());
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let (mut from, mut length) = (String::new(), 0usize);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let lower = line.to_ascii_lowercase();
        if let Some(v) = lower.strip_prefix("x-forwarded-for:") {
            from = v.trim().to_owned();
        }
        if let Some(v) = lower.strip_prefix("content-length:") {
            length = v.trim().parse().unwrap();
        }
        if line.trim().is_empty() {
            break;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    if first.contains(" /stream") {
        let head =
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\nevent: hello\ndata: {}\n\n";
        conn.write_all(head.as_bytes()).unwrap();
        std::thread::sleep(Duration::from_secs(30));
        return;
    }
    let said = format!(
        "{} from {from} body {}",
        first.trim(),
        String::from_utf8_lossy(&body)
    );
    let reply = format!(
        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\n\r\n{said}",
        said.len()
    );
    conn.write_all(reply.as_bytes()).unwrap();
}

fn server(name: &str, valkrie: String) -> (String, common::Vault) {
    let vault = common::Vault::new(name);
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
            let app = serve(config, Default::default(), Some(valkrie));
            let app = app.into_make_service_with_connect_info::<SocketAddr>();
            axum::serve(listener, app).await.unwrap();
        });
    });
    let addr = rx.recv().unwrap();
    (format!("http://{addr}"), vault)
}

#[test]
fn what_it_does_not_serve_goes_to_valkrie_sync() {
    let (base, _vault) = server("passed", upstream());
    let said = ureq::get(format!("{base}/calendar?days=1"))
        .call()
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    assert_eq!(said, "GET /calendar?days=1 HTTP/1.1 from 127.0.0.1 body ");
    let posted = ureq::post(format!("{base}/lesley/send"))
        .send("hi")
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    assert_eq!(posted, "POST /lesley/send HTTP/1.1 from 127.0.0.1 body hi");
}

#[test]
fn legacy_reaches_valkrie_syncs_own_route_and_native_stays_here() {
    let (base, _vault) = server("legacy", upstream());
    let said = ureq::get(format!("{base}/legacy/todos"))
        .call()
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    assert!(said.starts_with("GET /todos HTTP/1.1"), "{said}");
    let stamp = ureq::get(format!("{base}/vault/stamp"))
        .call()
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    assert!(stamp.contains("\"vault\""), "{stamp}");
}

#[test]
fn an_event_stream_comes_through_while_open() {
    let (base, _vault) = server("stream", upstream());
    let mut answer = ureq::get(format!("{base}/stream")).call().unwrap();
    let mut reader = BufReader::new(answer.body_mut().as_reader());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    assert_eq!(line, "event: hello\n");
}
