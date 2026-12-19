//! Hint scanning, labels and narrowing.

use super::*;
use crate::term::screen::Screen;

fn exists(p: &Path) -> bool {
    ["src/main.rs", "Cargo.toml", "a b"].contains(&p.to_str().unwrap())
}

#[test]
fn scan_table() {
    let url = |s: &str| Target::Url(s.into());
    let path = |s: &str, line| Target::Path(s.into(), line);
    type Case = (&'static str, Vec<(usize, usize, Target)>);
    let cases: &[Case] = &[
        (
            "see https://x.org/a?b=1.",
            vec![(4, 23, url("https://x.org/a?b=1"))],
        ),
        ("(http://h:80/p)", vec![(1, 14, url("http://h:80/p"))]),
        (
            "error at src/main.rs:12:3: bad",
            vec![(9, 20, path("src/main.rs", Some(12)))],
        ),
        ("M Cargo.toml", vec![(2, 12, path("Cargo.toml", None))]),
        ("missing.rs and ./ and ..", vec![]),
        ("plain words only", vec![]),
    ];
    for (text, want) in cases {
        assert_eq!(&scan(text, exists), want, "{text}");
    }
}

#[test]
fn labels_one_or_two_letters() {
    assert_eq!(labels(3), ["a", "s", "d"]);
    let many = labels(30);
    assert_eq!((many[0].as_str(), many[29].as_str()), ("aa", "sf"));
}

#[test]
fn typing_narrows_then_opens() {
    let hint = |label: &str| Hint {
        label: label.into(),
        row: 0,
        c0: 0,
        c1: 1,
        target: Target::Url(format!("https://{label}")),
    };
    let mut h = Hints {
        items: vec![hint("aa"), hint("as")],
        typed: String::new(),
    };
    assert_eq!(h.key(Some('a')), Step::Stay);
    assert_eq!(h.key(None), Step::Stay);
    assert_eq!(h.key(Some('A')), Step::Stay);
    assert_eq!(
        h.key(Some('s')),
        Step::Open(Target::Url("https://as".into()))
    );
    h.typed.clear();
    assert_eq!(h.key(Some('z')), Step::Exit);
    h.typed.clear();
    assert_eq!(h.key(None), Step::Exit);
}

#[test]
fn build_places_labels_on_the_grid() {
    let mut s = Screen::new(40, 3);
    s.feed("é https://a.io\r\n".as_bytes());
    let spans = spans(&s.term, Path::new("/nonexistent"));
    let h = label(spans, &[]);
    assert_eq!(h.items.len(), 1);
    let it = &h.items[0];
    assert_eq!((it.label.as_str(), it.row, it.c0, it.c1), ("a", 0, 2, 14));
}

#[test]
fn paths_are_asked_once_in_order_and_kept_by_the_answers() {
    let mut s = Screen::new(60, 3);
    s.feed(b"a.rs https://u.io gone.rs\r\nsrc/b.rs\r\n");
    let spans = spans(&s.term, Path::new("/w"));
    let asked = paths(&spans);
    let want: Vec<PathBuf> = ["/w/a.rs", "/w/gone.rs", "/w/src/b.rs"]
        .map(PathBuf::from)
        .into();
    assert_eq!(asked, want);
    let h = label(spans, &[true, false, true]);
    let kept: Vec<_> = h
        .items
        .iter()
        .map(|i| (i.label.as_str(), i.target.clone()))
        .collect();
    assert_eq!(
        kept,
        [
            ("a", Target::Path("/w/a.rs".into(), None)),
            ("s", Target::Url("https://u.io".into())),
            ("d", Target::Path("/w/src/b.rs".into(), None)),
        ]
    );
}
