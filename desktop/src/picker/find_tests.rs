//! The full-text search's asks and how its finds join the local match.

use valerie_proto::past::Past;

use super::find::{Asks, Found, words};
use super::item::Item;
use super::past::item;
use super::state::{Key, Picker};

#[test]
fn keystrokes_ask_one_at_a_time_and_the_latest_words_follow() {
    let mut a = Asks::default();
    let s = |w: &str| Some(w.to_owned());
    assert_eq!(a.typed(s("sp")), s("sp"));
    assert_eq!(a.typed(s("spr")), None);
    assert_eq!(a.typed(s("spri")), None);
    assert_eq!(a.answered(), s("spri"));
    assert_eq!(a.answered(), None);
    assert_eq!(a.typed(None), None);
    assert_eq!(a.typed(s("spri")), None, "asked already");
    assert_eq!(
        (words("!  spring rests "), words("spring"), words("! ")),
        (s("spring rests"), None, None)
    );
}

fn session(host: &str, id: &str, title: &str) -> Item {
    let p = Past {
        session: id.into(),
        host: host.into(),
        cwd: "/home/u/src/valerie".into(),
        title: title.into(),
        prompt: "p".into(),
        messages: 2,
        ..Past::default()
    };
    item(p, 0)
}

#[test]
fn what_the_server_finds_joins_the_local_match() {
    let rows = vec![
        session("hub1", "aa", "Spring never settles"),
        session("hub1", "bb", "Todo tidy"),
    ];
    let mut p = Picker::new(rows, "!");
    p.key(Key {
        key: "s",
        text: Some("spring"),
        ctrl: false,
        alt: false,
    });
    let labels = |p: &Picker| -> Vec<String> {
        let at = p.ranked.rows.iter();
        at.map(|&i| p.items[i].label.clone()).collect()
    };
    assert_eq!(labels(&p), ["Spring never settles"]);
    let more = vec![
        session("hub1", "bb", "Todo tidy"),
        session("gpu-001", "cc", "Cache warmup"),
    ];
    p.found("spring".into(), more.clone());
    assert_eq!(
        labels(&p),
        ["Spring never settles", "Todo tidy", "Cache warmup"]
    );
    p.found("sp".into(), more);
    assert_eq!(
        labels(&p),
        ["Spring never settles"],
        "an answer for older words"
    );
    assert_eq!(p.items.len(), 3, "no row twice");
    let none = Found::default();
    let mut ranked = p.ranked.clone();
    none.add("!x", &p.items, &mut ranked);
    assert_eq!(ranked, p.ranked);
}
