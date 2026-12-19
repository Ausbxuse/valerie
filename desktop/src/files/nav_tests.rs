//! Tests of the files column's keys: moving, going in and up, opening, the filter, hidden files.

use super::*;

fn listing(names: &[(&str, bool)]) -> Listing {
    let entries = names
        .iter()
        .map(|&(n, d)| Entry {
            name: n.into(),
            is_dir: d,
            ..Entry::default()
        })
        .collect();
    Listing {
        entries,
        error: None,
    }
}

/// /w with folders a, b and files x.md, .h; /w/a with one.txt; / with w.
fn world() -> Nav {
    let mut n = Nav::new("/w".into(), Opts::default());
    n.loaded("/".into(), listing(&[("w", true)]));
    let first = n.loaded(
        "/w".into(),
        listing(&[("x.md", false), ("b", true), ("a", true), (".h", false)]),
    );
    assert_eq!(first, Out::Load(vec!["/w/a".into()]));
    n.loaded("/w/a".into(), listing(&[("one.txt", false)]));
    n
}

fn sel(n: &Nav) -> String {
    n.selected()
        .map(|(e, _)| e.name.clone())
        .unwrap_or_default()
}

#[test]
fn moves_and_opens() {
    let mut n = world();
    assert_eq!(sel(&n), "a");
    n.key("j", Some("j"));
    n.key("j", Some("j"));
    assert_eq!(sel(&n), "x.md");
    n.key("j", Some("j"));
    assert_eq!(sel(&n), "x.md", "stops at the end");
    n.key("g", Some("g"));
    n.key("g", Some("g"));
    assert_eq!(sel(&n), "a");
    n.key("G", Some("G"));
    assert_eq!(n.key("enter", None), Out::Open("/w/x.md".into()));
    assert_eq!(n.key("q", Some("q")), Out::Close);
}

#[test]
fn in_and_back_up_keeps_the_place() {
    let mut n = world();
    n.key("l", Some("l"));
    assert_eq!(n.cwd, Path::new("/w/a"));
    assert_eq!(sel(&n), "one.txt");
    n.key("h", Some("h"));
    assert_eq!(n.cwd, Path::new("/w"));
    assert_eq!(sel(&n), "a", "the folder just left");
    n.key("h", Some("h"));
    assert_eq!((n.cwd.as_path(), sel(&n).as_str()), (Path::new("/"), "w"));
}

#[test]
fn filter_and_hidden() {
    let mut n = world();
    n.key("/", Some("/"));
    n.key("x", Some("x"));
    assert!(n.typing);
    assert_eq!((n.rows.len(), sel(&n).as_str()), (1, "x.md"));
    n.key("enter", None);
    assert!(!n.typing && n.filter == "x");
    n.key("escape", None);
    assert_eq!(n.rows.len(), 3, "Esc clears the filter first");
    n.key(".", Some("."));
    assert_eq!(n.rows.len(), 4);
    assert_eq!(n.key("z", Some("z")), Out::Ignored);
}

#[test]
fn every_key_as_before() {
    let mut n = world();
    n.key("down", None);
    assert_eq!(sel(&n), "b");
    n.key("up", None);
    n.key("k", Some("k"));
    assert_eq!(sel(&n), "a", "stops at the top");
    n.key("right", None);
    assert_eq!(n.cwd, Path::new("/w/a"));
    n.key("left", None);
    assert_eq!(n.cwd, Path::new("/w"));
    n.key("enter", None);
    n.key("-", Some("-"));
    assert_eq!((n.cwd.as_path(), sel(&n).as_str()), (Path::new("/w"), "a"));
    n.key("h", Some("H"));
    assert_eq!(n.cwd, Path::new("/w"), "shift+h is not h");
    assert_eq!(n.key("g", None), Out::Ignored, "g typing nothing");
    assert_eq!(n.key("u", Some("u")), Out::Ignored, "u is no prefix");
    n.key("g", Some("g"));
    n.key("j", Some("j"));
    assert_eq!(sel(&n), "b");
    n.key("f", Some("f"));
    assert!(n.typing, "f filters too");
    n.key("backspace", None);
    n.key("escape", None);
    assert!(!n.typing);
    assert_eq!(n.key("escape", None), Out::Close);
    n.key("/", Some("/"));
    n.key("a", Some("a"));
    n.key("enter", None);
    assert_eq!(n.key("q", Some("q")), Out::Close, "q closes with a filter");
}
