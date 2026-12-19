//! The vault routes in-process against a temporary vault (never the user's ~/Valkrie): the
//! todo stream, a change and its undo, the trash, Home.times, the kept versions and a restore;
//! backlinks following notes as they are written.

mod common;

use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::time::Duration;

use common::{http, Vault, HOME};

use valerie_proto::vault::{At, Backlinks, Place, Restore, TodoLine, TodoOp, Version};
use valerie_proto::{routes, Event};

/// The todo lists the stream sends.
fn lists<'a>(reader: impl Read + 'a) -> impl Iterator<Item = Vec<TodoLine>> + 'a {
    BufReader::new(reader)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str(line.strip_prefix("data: ")?).ok())
        .filter_map(|e| match e {
            Event::Todos(lines) => Some(lines),
            _ => None,
        })
}

/// Sends `op`: its status, and the change that undoes it.
fn op(url: &str, op: &TodoOp) -> (u16, Option<TodoOp>) {
    let mut answer = http()
        .post(format!("{url}{}", routes::TODO_OP))
        .send_json(op)
        .unwrap();
    let status = answer.status().as_u16();
    (status, answer.body_mut().read_json().ok())
}

fn tea() -> At {
    At {
        line: 1,
        raw: "- [ ] Tea ➕ 2026-12-01".into(),
    }
}

#[test]
fn follow_change_and_undo() {
    let vault = Vault::new("change");
    let url = vault.serve();
    let mut stream = http()
        .get(format!("{url}{}", routes::TODOS))
        .call()
        .unwrap();
    let mut lists = lists(stream.body_mut().as_reader());
    let first = lists.next().unwrap();
    assert_eq!(first.len(), 6);
    assert_eq!(
        (first[2].text.as_str(), first[2].done),
        ("Milk", Some(true))
    );

    let (status, undo) = op(
        &url,
        &TodoOp::Toggle {
            at: tea(),
            done: true,
        },
    );
    assert_eq!(status, 200);
    let ticked = lists.next().unwrap();
    assert_eq!(ticked[1].raw, "- [x] Tea ➕ 2026-12-01");
    assert!(ticked[1].done_on.is_some(), "the tick is in Home.times");
    assert!(vault.read("Home.times").contains("\tdone\tTea\n"));

    assert_eq!(op(&url, &undo.unwrap()).0, 200);
    // (A list may come between, read after Home.times was written and before Home.md was.)
    let back = lists.find(|l| l[1].raw == "- [ ] Tea ➕ 2026-12-01");
    assert_eq!(back.unwrap()[1].done_on, None);

    // Someone changed the line meanwhile: the change is refused.
    let stale = At {
        line: 1,
        raw: "- [ ] Coffee".into(),
    };
    assert_eq!(op(&url, &TodoOp::Remove { at: stale }).0, 409);
}

#[test]
fn a_removed_line_goes_to_the_trash_and_comes_back() {
    let vault = Vault::new("trash");
    let url = vault.serve();
    let (status, undo) = op(&url, &TodoOp::Remove { at: tea() });
    assert_eq!(status, 200);
    assert!(!vault.read("Home.md").contains("Tea"));
    assert!(vault
        .read(".trash/Home.md removed lines.txt")
        .contains("\t- [ ] Tea ➕ 2026-12-01\n"));
    op(&url, &undo.unwrap());
    assert_eq!(vault.read("Home.md"), HOME);
    let add = TodoOp::Add {
        place: Place::End,
        raw: "- [ ] Bread".into(),
    };
    assert_eq!(op(&url, &add).0, 200);
    assert!(vault
        .read("Home.md")
        .ends_with("- a thought\n- [ ] Bread\n"));
}

#[test]
fn versions_are_kept_and_restored() {
    let vault = Vault::new("history");
    let url = vault.serve();
    op(
        &url,
        &TodoOp::Toggle {
            at: tea(),
            done: true,
        },
    );
    let mut answer = http()
        .get(format!("{url}{}", routes::TODO_HISTORY))
        .call()
        .unwrap();
    let versions: Vec<Version> = answer.body_mut().read_json().unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].summary, "ticked \"Tea\"");
    let restore = Restore {
        name: versions[0].name.clone(),
    };
    let done = http()
        .post(format!("{url}{}", routes::TODO_RESTORE))
        .send_json(&restore);
    assert_eq!(done.unwrap().status().as_u16(), 204);
    assert_eq!(vault.read("Home.md"), HOME);
    assert!(kept(&vault.root()) == 2, "the replaced text is kept too");
    let bad = Restore {
        name: "../Home.md".into(),
    };
    let refused = http()
        .post(format!("{url}{}", routes::TODO_RESTORE))
        .send_json(&bad);
    assert_eq!(refused.unwrap().status().as_u16(), 400);
}

fn kept(root: &Path) -> usize {
    std::fs::read_dir(root.join(".valkrie/history/Home.md"))
        .unwrap()
        .count()
}

/// The notes linking to `path`, as the route answers.
fn backlinks(url: &str, path: &str) -> Backlinks {
    let at = format!("{url}{}?path={path}", routes::BACKLINKS);
    http()
        .get(at)
        .call()
        .unwrap()
        .body_mut()
        .read_json()
        .unwrap()
}

/// Asks until `done` holds (the watch re-reads a note just after it is written).
fn until(url: &str, path: &str, done: impl Fn(&Backlinks) -> bool) -> Backlinks {
    for _ in 0..100 {
        let now = backlinks(url, path);
        if done(&now) {
            return now;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    backlinks(url, path)
}

#[test]
fn backlinks_follow_the_notes() {
    let vault = Vault::new("links");
    let note = |p: &str, t: &str| std::fs::write(vault.root().join(p), t).unwrap();
    note("Garden.md", "# Garden plan\n\nThe week is on [[Home]].\n");
    let url = vault.serve();
    let home = until(&url, "Home.md", |b| !b.links.is_empty());
    assert_eq!(home.note, "Home.md");
    assert_eq!(home.links[0].quote, "The week is on Home.");
    std::fs::create_dir_all(vault.root().join("deep")).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    note(
        "deep/Seeds.md",
        "# Seeds\n\nBack to [the garden](../Garden.md).\n",
    );
    let garden = until(&url, "Garden.md", |b| !b.links.is_empty());
    assert_eq!(
        (garden.links[0].path.as_str(), garden.links[0].line),
        ("deep/Seeds.md", 3)
    );
    note("Garden.md", "# Garden plan\n");
    assert!(until(&url, "Home.md", |b| b.links.is_empty())
        .links
        .is_empty());
}
