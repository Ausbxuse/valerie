//! The phone's agent extras against the fake agent: its terminal as it looks, keys typed into
//! it (a line the bash agent then logs), refused keys typing nothing, and the page of its
//! conversation before what the phone holds.

mod common;
mod fake;

use std::time::{Duration, Instant};

use common::http;
use fake::Fake;
use valerie_proto::past::Earlier;
use valerie_proto::terminal::Terminal;
use valerie_proto::{routes, Event, Role};

fn listed(url: &str) -> u32 {
    let mut agents = http()
        .get(format!("{url}{}", routes::AGENTS))
        .call()
        .unwrap();
    let text = agents.body_mut().as_reader();
    let lines = std::io::BufRead::lines(std::io::BufReader::new(text));
    let pid = lines.map_while(Result::ok).find_map(|l| {
        match serde_json::from_str(l.strip_prefix("data: ")?).ok()? {
            Event::Agents(list) => list.first().map(|a| a.pid),
            _ => None,
        }
    });
    pid.expect("the agent shows up")
}

fn keys(url: &str, pid: u32, body: serde_json::Value) -> u16 {
    let at = format!("{url}{}", routes::KEYS.replace("{pid}", &pid.to_string()));
    http().post(at).send_json(body).unwrap().status().as_u16()
}

fn earlier(url: &str, pid: u32, q: &str) -> Earlier {
    let at = format!(
        "{url}{}?{q}",
        routes::EARLIER.replace("{pid}", &pid.to_string())
    );
    http()
        .get(at)
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap()
}

#[test]
fn the_terminal_is_shown_typed_into_and_its_history_paged() {
    let fake = Fake::start("terminal");
    let url = fake.serve(&fake.socket);
    let pid = listed(&url);
    let refused = serde_json::json!({"keys": [{"text": "nope"}, {"key": "rm -rf"}]});
    assert_eq!(keys(&url, pid, refused), 400);
    let typed = serde_json::json!({"keys": [{"text": "from the phone"}, {"key": "Enter"}]});
    assert_eq!(keys(&url, pid, typed), 204);
    let transcript = fake.dir.join("projects/-fake/s1.jsonl");
    let began = Instant::now();
    while !std::fs::read_to_string(&transcript)
        .unwrap_or_default()
        .contains("from the phone")
    {
        assert!(
            began.elapsed() < Duration::from_secs(5),
            "the line never came"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    // (Nothing of the refused request was typed before it.)
    assert!(!std::fs::read_to_string(&transcript)
        .unwrap()
        .contains("nope"));
    let at = format!(
        "{url}{}",
        routes::TERMINAL.replace("{pid}", &pid.to_string())
    );
    let term: Terminal = http()
        .get(at)
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap();
    assert_eq!((term.cols, term.rows), (120, 30));
    assert!(term.ansi.contains("from the phone"), "{:?}", term.ansi);
    // The phone holds the reply: the page before it is the line typed.
    let page = earlier(&url, pid, "shown=1");
    assert_eq!(page.from, 0);
    assert_eq!(page.messages.len(), 1);
    assert_eq!(
        (page.messages[0].role, page.messages[0].text.as_str()),
        (Role::User, "from the phone")
    );
    assert!(earlier(&url, pid, "before=0").messages.is_empty());
}
