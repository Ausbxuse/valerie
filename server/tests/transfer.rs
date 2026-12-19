//! Sending between devices over a real server: a text and a file reach the phone's inbox, an
//! upload that broke off goes on, a damaged one is refused, and a computer collects its own.

mod common;

use std::io::{BufRead, BufReader};
use std::path::Path;
use std::time::{Duration, Instant};

use common::{http, Vault};
use sha2::{Digest, Sha256};
use valerie_proto::transfer::{Device, Kind, NewTransfer, Sent, Transfer};
use valerie_proto::{routes, Event};

/// The device's inbox as its stream says it, until `enough`; the stream then ends.
fn inbox(url: &str, device: &str, os: &str, enough: usize) -> Vec<Transfer> {
    let mut answer = ureq::get(format!("{url}{}", routes::inbox(device, os)))
        .call()
        .unwrap();
    let lines = BufReader::new(answer.body_mut().as_reader()).lines();
    for line in lines.map_while(Result::ok) {
        let event = line.strip_prefix("data: ").map(serde_json::from_str);
        if let Some(Ok(Event::Inbox(waiting))) = event {
            if waiting.len() >= enough {
                return waiting;
            }
        }
    }
    panic!("the inbox stream ended");
}

fn send(url: &str, new: &NewTransfer) -> Sent {
    let mut answer = http()
        .post(format!("{url}{}", routes::TRANSFERS))
        .send_json(new)
        .unwrap();
    assert_eq!(answer.status(), 200);
    answer.body_mut().read_json().unwrap()
}

fn put(url: &str, id: &str, offset: usize, bytes: &[u8]) -> u16 {
    let url = format!("{url}{}?offset={offset}", routes::transfer(id));
    http().put(url).send(bytes).unwrap().status().as_u16()
}

fn hex(bytes: &[u8]) -> String {
    let sum = Sha256::digest(bytes);
    sum.iter().map(|b| format!("{b:02x}")).collect()
}

fn file(to: &str, bytes: &[u8]) -> NewTransfer {
    NewTransfer {
        to: to.into(),
        from: "desk".into(),
        name: "../a b.bin".into(),
        size: bytes.len() as u64,
        sha256: hex(bytes),
        text: None,
    }
}

fn text(to: &str, text: &str) -> NewTransfer {
    NewTransfer {
        to: to.into(),
        from: "desk".into(),
        text: Some(text.into()),
        ..NewTransfer::default()
    }
}

#[test]
fn a_text_waits_for_the_phone() {
    let vault = Vault::new("send-text");
    let url = vault.serve();
    let refused = http()
        .post(format!("{url}/transfers"))
        .send_json(text("phone", "hi"))
        .unwrap();
    assert_eq!(refused.status(), 404, "no phone yet");
    inbox(&url, "Fold8", "android", 0);
    let sent = send(&url, &text("phone", "https://lucide.dev"));
    assert_eq!(sent.device.name, "Fold8");
    assert_eq!(sent.transfer.kind, Kind::Link);
    let waiting = inbox(&url, "Fold8", "android", 1);
    assert_eq!(waiting[0].text.as_deref(), Some("https://lucide.dev"));
    let one = format!("{url}{}", routes::transfer(&waiting[0].id));
    assert_eq!(http().delete(&one).call().unwrap().status(), 204);
    assert_eq!(http().delete(&one).call().unwrap().status(), 404);
    assert!(inbox(&url, "Fold8", "android", 0).is_empty());
    let mut answer = http().get(format!("{url}/devices")).call().unwrap();
    let devices: Vec<Device> = answer.body_mut().read_json().unwrap();
    assert!(devices.iter().any(|d| d.name == "Fold8" && d.online));
}

#[test]
fn an_upload_goes_on_and_is_checked() {
    let vault = Vault::new("send-file");
    let url = vault.serve();
    inbox(&url, "Fold8", "android", 0);
    let bytes: Vec<u8> = (0..3_000_000u32).map(|n| (n % 251) as u8).collect();
    let id = send(&url, &file("fold", &bytes)).transfer.id;
    assert_eq!(put(&url, &id, 0, &bytes[..1_000_000]), 500, "bytes missing");
    assert_eq!(
        put(&url, &id, 0, &bytes[..9]),
        409,
        "not from the start again"
    );
    assert!(inbox(&url, "Fold8", "android", 0).is_empty(), "not ready");
    assert_eq!(put(&url, &id, 1_000_000, &bytes[1_000_000..]), 200);
    let waiting = inbox(&url, "Fold8", "android", 1);
    assert_eq!(waiting[0].name, "a b.bin");
    let rest = format!("{url}{}/data?offset=2999990", routes::transfer(&id));
    let mut answer = http().get(rest).call().unwrap();
    let tail = answer.body_mut().read_to_vec().unwrap();
    assert_eq!(tail, bytes[2_999_990..]);

    let id = send(&url, &file("fold", b"right")).transfer.id;
    assert_eq!(put(&url, &id, 0, b"wrong"), 500, "damaged");
    assert_eq!(put(&url, &id, 0, b"right"), 200, "from the start again");
}

#[test]
fn a_computer_collects_what_was_sent_to_it() {
    let vault = Vault::new("collect");
    let url = vault.serve();
    let dir = vault.0.join("dl");
    let (hub, into) = (url.clone(), dir.clone());
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(valerie_server::transfer::collect::follow(
            hub,
            "laptop".into(),
            into,
        ));
    });
    wait(|| {
        let mut answer = http().get(format!("{url}/devices")).call().unwrap();
        let devices: Vec<Device> = answer.body_mut().read_json().unwrap();
        devices.iter().any(|d| d.name == "laptop")
    });
    let bytes = vec![7u8; 2_000_000];
    let id = send(&url, &file("laptop", &bytes)).transfer.id;
    assert_eq!(put(&url, &id, 0, &bytes), 200);
    wait(|| read(&dir.join("a b.bin")) == bytes);
    let gone = format!("{url}{}", routes::transfer(&id));
    wait(|| http().get(&gone).call().unwrap().status() == 404);
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

fn wait(mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(10), "in time");
        std::thread::sleep(Duration::from_millis(20));
    }
}
