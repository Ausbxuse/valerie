//! The server in-process against a fake `~/.claude` and a private tmux server, whose one "agent"
//! is bash: like Claude Code it writes its session file, then logs each line it reads into its
//! transcript with a reply; another asks a numbered question and logs the keys it gets. The
//! user's tmux and agents are out of reach.

mod common;
mod fake;

use std::io::{BufRead, BufReader, Read};

use common::http;
use fake::{Fake, ASKER};
use valerie_proto::{routes, Ask, Choice, Event, Message, Role, Working};

/// The stream's events, one per `data:` line.
fn events(reader: impl Read) -> impl Iterator<Item = Event> {
    BufReader::new(reader)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(line.strip_prefix("data: ")?).ok())
}

/// The fake agent's pid, once the server lists it.
fn listed(url: &str) -> u32 {
    let mut agents = http()
        .get(format!("{url}{}", routes::AGENTS))
        .call()
        .unwrap();
    let pid = events(agents.body_mut().as_reader()).find_map(|e| match e {
        Event::Agents(list) => list.first().map(|a| a.pid),
        _ => None,
    });
    pid.expect("the agent shows up")
}

fn send(url: &str, pid: u32, text: &str) -> u16 {
    let request = http().post(format!("{url}{}", routes::send(pid)));
    request
        .send_json(serde_json::json!({ "text": text }))
        .unwrap()
        .status()
        .as_u16()
}

fn said(role: Role, text: &str) -> Message {
    Message::said(role, text)
}

#[test]
fn list_send_and_follow() {
    let fake = Fake::start("send");
    let url = fake.serve(&fake.socket);
    let pid = listed(&url);
    assert_eq!(send(&url, pid, "hello valerie"), 204);

    let mut stream = http()
        .get(format!("{url}{}", routes::stream(pid)))
        .call()
        .unwrap();
    let mut stream = events(stream.body_mut().as_reader());
    let hello = vec![
        said(Role::User, "hello valerie"),
        said(Role::Assistant, "echo hello valerie"),
    ];
    assert_eq!(stream.next(), Some(Event::Reset(hello)));

    let line = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"later"}]}}"#;
    let transcript = fake.dir.join("projects/-fake/s1.jsonl");
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(transcript)
        .unwrap();
    std::io::Write::write_all(&mut file, format!("{line}\n").as_bytes()).unwrap();
    assert_eq!(
        stream.next(),
        Some(Event::Message(said(Role::Assistant, "later")))
    );
}

#[test]
fn agents_outside_the_tmux_server_are_not_served() {
    let fake = Fake::start("scope");
    let pid = listed(&fake.serve(&fake.socket));
    let elsewhere = fake.serve("/nowhere");
    let mut agents = http()
        .get(format!("{elsewhere}{}", routes::AGENTS))
        .call()
        .unwrap();
    assert_eq!(
        events(agents.body_mut().as_reader()).next(),
        Some(Event::Agents(vec![]))
    );
    assert_eq!(send(&elsewhere, pid, "x"), 404);
}

fn post(url: &str, path: String, body: serde_json::Value) -> u16 {
    let request = http().post(format!("{url}{path}"));
    request.send_json(body).unwrap().status().as_u16()
}

/// The stream's events up to and including the first that `last` picks.
fn until(stream: &mut impl Iterator<Item = Event>, last: impl Fn(&Event) -> bool) -> Vec<Event> {
    let mut seen = Vec::new();
    for event in stream.by_ref() {
        let done = last(&event);
        seen.push(event);
        if done {
            return seen;
        }
    }
    panic!("the stream ended after {seen:?}");
}

#[test]
fn answer_the_question_then_interrupt() {
    let fake = Fake::run("ask", ASKER);
    let url = fake.serve(&fake.socket);
    let pid = listed(&url);
    let mut stream = http()
        .get(format!("{url}{}", routes::stream(pid)))
        .call()
        .unwrap();
    let mut stream = events(stream.body_mut().as_reader());
    let asked = until(&mut stream, |e| matches!(e, Event::Ask(Some(_))));
    let choice = |key: &str, label: &str| Choice {
        key: key.into(),
        label: label.into(),
        ..Choice::default()
    };
    let ask = Ask {
        title: "Bash command".into(),
        detail: vec!["Clean the build".into(), "Do you want to proceed?".into()],
        command: "rm -rf build".into(),
        choices: vec![
            choice("1", "Yes"),
            choice("2", "No, and tell Claude what to do differently (esc)"),
        ],
        selected: 0,
        // the fake's lines carry no times: since it began waiting (its session file)
        since_ms: 1000,
    };
    let working = Event::Working(Some(Working {
        since_ms: 1000,
        tokens: 0,
    }));
    assert!(asked.contains(&working), "{asked:?}");
    assert_eq!(asked.last(), Some(&Event::Ask(Some(ask))));

    let answer = |key: &str| post(&url, routes::answer(pid), serde_json::json!({ "key": key }));
    assert_eq!(answer("7"), 409, "not a choice on screen");
    assert_eq!(answer("1"), 200);
    let chose = Event::Message(said(Role::User, "chose 1"));
    let after = until(&mut stream, |e| *e == Event::Ask(None));
    assert!(after.contains(&chose), "{after:?}");
    assert_eq!(answer("1"), 409, "no longer asking");

    let interrupt = post(&url, routes::interrupt(pid), serde_json::json!(null));
    assert_eq!(interrupt, 204);
    let stopped = until(&mut stream, |e| *e == Event::Working(None));
    let interrupted = Event::Message(said(Role::User, "interrupted"));
    assert!(stopped.contains(&interrupted), "{stopped:?}");
}

#[test]
fn images_are_kept_in_the_agents_own_folder_and_served_back() {
    let fake = Fake::start("images");
    let url = fake.serve(&fake.socket);
    let pid = listed(&url);
    let png = b"\x89PNG\r\n\x1a\nfake picture".to_vec();
    let mut kept = http()
        .post(format!("{url}{}", routes::images(pid)))
        .send(&png[..])
        .unwrap();
    assert_eq!(kept.status().as_u16(), 200);
    let path = kept.body_mut().read_to_string().unwrap();
    let folder = fake.dir.join("projects/-fake/s1/images");
    assert!(path.starts_with(folder.to_str().unwrap()), "{path}");
    assert_eq!(std::fs::read(&path).unwrap(), png);
    let name = path.rsplit('/').next().unwrap();
    let mut back = http()
        .get(format!("{url}{}", routes::image(pid, name)))
        .call()
        .unwrap();
    assert_eq!(back.body_mut().read_to_vec().unwrap(), png);
    let refused = http()
        .post(format!("{url}{}", routes::images(pid)))
        .send(&b"text"[..]);
    assert_eq!(refused.unwrap().status().as_u16(), 400);
    let climb = http()
        .get(format!("{url}{}", routes::image(pid, "..%2Fs1.jsonl")))
        .call();
    assert_eq!(climb.unwrap().status().as_u16(), 400);
}
