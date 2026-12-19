//! Tests of the picker's rows: kinds, prefixes, scopes, `~` paths.

use super::*;

#[test]
fn a_first_prefix_narrows_to_its_kind() {
    for (query, want, rest) in [
        ("", None, ""),
        ("main", None, "main"),
        (">focus", Some(Kind::Action), "focus"),
        ("@ val", Some(Kind::Agent), "val"),
        ("#todo", Some(Kind::Column), "todo"),
        ("/src", Some(Kind::File), "src"),
        ("a>b", None, "a>b"),
        ("~", None, "~"),
        ("\"main", Some(Kind::Buffer), "main"),
        ("%wiki", Some(Kind::Tab), "wiki"),
        ("*fn main", Some(Kind::Grep), "fn main"),
        ("+hub1", Some(Kind::Host), "hub1"),
    ] {
        assert_eq!(scope(query), (want, rest), "{query}");
    }
    assert_eq!(Kind::Agent.title(), "agents");
    assert_eq!(Kind::Window.prefix(), Kind::Column.prefix());
}

#[test]
fn rows_say_what_they_go_to() {
    let a = Agent {
        host: String::new(),
        pid: 7,
        name: "valerie".into(),
        cwd: "/srv/valerie".into(),
        status: Status::Waiting,
        last: Vec::new(),
    };
    let it = Item::agent(&a);
    assert_eq!(
        (it.hay().as_str(), it.tone),
        ("valerie  /srv/valerie · asks", Tone::Asks)
    );
    assert_eq!((it.trail.as_str(), &it.go), ("@", &Go::Agent(a.id())));
    let f = Item::file(Path::new("/p/proj"), "/p/proj/src/main.rs".into());
    assert_eq!(
        (f.label.as_str(), f.detail.as_str()),
        ("src/main.rs", "proj")
    );
    let h = Header {
        caps: Vec::new(),
        mode: "TERM",
        place: "/p/proj/".into(),
        state: None,
        ..Header::default()
    };
    let c = Item::column(3, &h, true);
    assert_eq!(
        (c.label.as_str(), c.detail.as_str()),
        ("proj", "term · /p/proj/ · open now")
    );
    // a terminal at home and a bare one are named by their mode word
    let home = std::env::var("HOME").unwrap_or_default();
    for place in [String::new(), home.clone(), "~".into()] {
        let bare = Header { place, ..h.clone() };
        let c = Item::column(3, &bare, false);
        assert_eq!(c.label, "term", "{:?}", bare.place);
        assert!(c.hay().contains("term"));
    }
    assert_eq!(Item::column(0, &Header::default(), true).label, "agent");
}
