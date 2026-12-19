//! Tests of `nav`: categories from folders, grouping, the filter, and the yazi keys.

use valerie_proto::{Agent, Status};

use super::nav::{Mode, Nav, Out, category};

fn agent(pid: u32, name: &str, cwd: &str) -> Agent {
    Agent {
        host: String::new(),
        pid,
        name: name.into(),
        cwd: cwd.into(),
        status: Status::Idle,
        last: Vec::new(),
    }
}

/// The user's agents from the mockup.
fn nav() -> Nav {
    let agents = vec![
        agent(1, "nix-config", "/home/example/src/nix-config"),
        agent(2, "valerie", "/home/example/src/public/valerie"),
        agent(3, "org", "/home/example/org"),
        agent(4, "book", "/home/example/doc/book"),
        agent(5, "phd-app", "/home/example/doc/phd-app"),
        agent(6, "train", "/home/user/train"),
    ];
    Nav::new(agents, None)
}

fn names(n: &Nav) -> Vec<(&'static str, Vec<String>)> {
    let name = |at: usize| n.agents[at].name.clone();
    let groups = n.groups().into_iter();
    groups
        .map(|g| (g.name, g.items.iter().map(|l| name(l.at)).collect()))
        .collect()
}

fn keys(n: &mut Nav, ks: &str) -> Out {
    let mut out = Out::Stay;
    for k in ks.split(' ') {
        out = n.key(k, Some(k).filter(|k| k.chars().count() == 1));
    }
    out
}

fn on(n: &Nav) -> Option<&str> {
    n.selected().map(|a| a.name.as_str())
}

#[test]
fn the_category_comes_from_the_folder() {
    for (cwd, want) in [
        ("/home/example/src/public/valerie", "code"),
        ("~/src/x", "code"),
        ("/home/example/doc/book/ch5", "writing"),
        ("/home/example/src/nix-config", "system"),
        ("/home/example/org", "planning"),
        ("/Users/z/notes/org-roam", "planning"),
        ("/home/user/train", "other"),
        ("/home/example/srcx", "other"),
        ("", "other"),
    ] {
        assert_eq!(category(cwd), want, "{cwd}");
    }
}

#[test]
fn it_groups_by_category_in_list_order() {
    let n = nav();
    let want: Vec<(&str, Vec<String>)> = vec![
        ("code", vec!["valerie".into()]),
        ("writing", vec!["book".into(), "phd-app".into()]),
        ("system", vec!["nix-config".into()]),
        ("planning", vec!["org".into()]),
        ("other", vec!["train".into()]),
    ];
    assert_eq!(names(&n), want);
    assert_eq!(
        on(&Nav::new(nav().agents, Some(agent(5, "", "").id()))),
        Some("phd-app")
    );
}

#[test]
fn the_filter_keeps_groups_with_hits_and_marks_letters() {
    let mut n = nav();
    keys(&mut n, "i b k");
    assert_eq!((n.mode, n.query.as_str()), (Mode::Insert, "bk"));
    assert_eq!(names(&n), vec![("writing", vec!["book".to_string()])]);
    assert_eq!(n.groups()[0].items[0].hits, [0, 3]);
    assert_eq!(on(&n), Some("book"));
    // the category matches too
    n.query = "writ".into();
    assert_eq!(names(&n).len(), 1);
}

#[test]
fn insert_enter_opens_the_top_hit_and_esc_keeps_then_clears() {
    let mut n = nav();
    assert_eq!(
        keys(&mut n, "/ p h d enter"),
        Out::Open(agent(5, "", "").id())
    );
    assert_eq!(keys(&mut n, "escape"), Out::Stay);
    assert_eq!((n.mode, n.query.as_str()), (Mode::Normal, "phd"));
    assert_eq!(keys(&mut n, "escape"), Out::Stay);
    assert_eq!(n.query, "");
    assert_eq!(keys(&mut n, "escape"), Out::Close);
    assert_eq!(keys(&mut nav(), "q"), Out::Close);
    let mut n = nav();
    keys(&mut n, "i b k backspace");
    assert_eq!(n.query, "b");
}

#[test]
fn normal_keys_move_inside_and_between_columns() {
    let mut n = nav();
    assert_eq!((n.col, on(&n)), (1, Some("valerie")));
    keys(&mut n, "h j");
    assert_eq!((n.g, on(&n)), (1, Some("book")));
    keys(&mut n, "l j");
    assert_eq!(on(&n), Some("phd-app"));
    keys(&mut n, "g g");
    assert_eq!(on(&n), Some("book"));
    keys(&mut n, "G");
    assert_eq!(keys(&mut n, "enter"), Out::Open(agent(5, "", "").id()));
    keys(&mut n, "h G");
    assert_eq!(keys(&mut n, "enter"), Out::Open(agent(6, "", "").id()));
    // a new list keeps the selected agent
    let mut fewer = nav().agents;
    fewer.remove(0);
    n.set_agents(fewer);
    assert_eq!(on(&n), Some("train"));
}
