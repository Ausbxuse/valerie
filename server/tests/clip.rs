//! The shared clipboard: one clip, from whoever set it, told on its stream without the text.

mod common;

use std::io::{BufRead, BufReader};

use serde_json::{json, Value};
use valerie_proto::clip::{Clip, MAX};
use valerie_proto::Event;

#[test]
fn a_clip_set_here_is_read_and_told() {
    let vault = common::Vault::new("clip");
    let base = vault.serve();
    let http = common::http();
    let empty = http.get(format!("{base}/clip")).call().unwrap();
    assert_eq!(empty.status(), 404);

    let mut stream = http.get(format!("{base}/clip/stream")).call().unwrap();
    let mut lines = BufReader::new(stream.body_mut().as_reader()).lines();

    let mut set = http.post(format!("{base}/clip"));
    set = set.header("X-Valkrie-Device", "fold8");
    let answer: Value = set
        .send_json(json!({"text": "héllo"}))
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!(answer, json!({"ok": true}));

    let told = lines.find_map(|l| l.ok()?.strip_prefix("data: ").map(str::to_owned));
    let Event::Clip(told) = serde_json::from_str(&told.unwrap()).unwrap() else {
        panic!("a clip event")
    };
    assert_eq!(told.from, "fold8");

    let mut got = http.get(format!("{base}/clip")).call().unwrap();
    let clip: Clip = got.body_mut().read_json().unwrap();
    assert_eq!((clip.text.as_str(), clip.from.as_str()), ("héllo", "fold8"));
    assert_eq!(clip.at, told.at);
    assert!(clip.age < 5.0);

    let big = http.post(format!("{base}/clip"));
    let refused = big.send_json(json!({"text": "x".repeat(MAX + 1)})).unwrap();
    assert_eq!(refused.status(), 413);
    let mut still = http.get(format!("{base}/clip")).call().unwrap();
    let clip: Clip = still.body_mut().read_json().unwrap();
    assert_eq!(clip.text, "héllo");
}
