//! Tests of `refs`: numbers in words, the references on a page, their targets by text, and the
//! labels on the ones that resolve.

use super::super::select::tests::page;
use super::super::words::{Line, PageWords, Word};
use super::*;

#[test]
fn numbers_of_words() {
    let cases = [
        ("3", Some("3")),
        ("3.", Some("3")),
        ("3:", Some("3")),
        ("(4)", Some("4")),
        ("(4),", Some("4")),
        ("2.1", Some("2.1")),
        ("2.1.", Some("2.1")),
        ("3a", Some("3a")),
        ("§2", Some("2")),
        ("3rd", None),
        ("x", None),
        ("12ms", None),
    ];
    for (w, want) in cases {
        assert_eq!(num_of(w).as_deref(), want, "{w}");
    }
}

fn sample() -> Vec<PageWords> {
    let p1 = page(&[
        (100.0, &[(50.0, "1"), (60.0, "Introduction")]),
        (
            120.0,
            &[(50.0, "As"), (70.0, "Figure"), (110.0, "2"), (120.0, "and")],
        ),
        (
            140.0,
            &[
                (50.0, "see"),
                (80.0, "[2,"),
                (100.0, "3]"),
                (150.0, "Eq."),
                (170.0, "(1)"),
            ],
        ),
        (
            160.0,
            &[(50.0, "x"), (60.0, "="), (70.0, "y"), (280.0, "(1)")],
        ),
        (180.0, &[(50.0, "Figure"), (90.0, "1:"), (110.0, "A")]),
        (200.0, &[(50.0, "Section"), (100.0, "2.1."), (150.0, "§3")]),
    ]);
    let mut p2 = page(&[
        (100.0, &[(50.0, "Figure"), (90.0, "2:"), (110.0, "Bars.")]),
        (140.0, &[(50.0, "1."), (60.0, "A"), (70.0, "numbered")]),
        (220.0, &[(50.0, "[2]"), (70.0, "D."), (90.0, "Kingma")]),
        (240.0, &[(50.0, "[3]"), (70.0, "K."), (90.0, "He")]),
    ]);
    // a heading, set taller than the body
    let a = p2.words.len();
    let word = |r, t: &str| Word { r, text: t.into() };
    p2.words.push(word([50.0, 60.0, 70.0, 74.0], "2.1"));
    p2.words.push(word([75.0, 60.0, 130.0, 74.0], "Settling"));
    p2.lines.push(Line {
        r: [50.0, 60.0, 130.0, 74.0],
        words: a..a + 2,
    });
    vec![p1, p2]
}

#[test]
fn references_on_a_page() {
    let pages = sample();
    let got: Vec<(RefKind, String)> = find_refs(&pages[0], 0)
        .into_iter()
        .map(|r| (r.kind, r.num))
        .collect();
    let want = [
        (RefKind::Figure, "2"),
        (RefKind::Cite, "2"),
        (RefKind::Cite, "3"),
        (RefKind::Equation, "1"),
        (RefKind::Equation, "1"),
        (RefKind::Figure, "1"),
        (RefKind::Section, "2.1"),
        (RefKind::Section, "3"),
    ];
    let want: Vec<(RefKind, String)> = want.iter().map(|(k, n)| (*k, n.to_string())).collect();
    assert_eq!(got, want);
}

#[test]
fn targets_by_text() {
    let pages = sample();
    let first = |k, n| {
        candidates(&pages, k, n)
            .first()
            .map(|t| (t.page, t.rect[1]))
    };
    assert_eq!(first(RefKind::Figure, "2"), Some((1, 100.0)));
    assert_eq!(first(RefKind::Figure, "1"), Some((0, 180.0)));
    assert_eq!(first(RefKind::Cite, "3"), Some((1, 240.0)));
    assert_eq!(first(RefKind::Equation, "1"), Some((0, 160.0)));
    assert_eq!(first(RefKind::Section, "2.1"), Some((1, 60.0)));
    assert_eq!(first(RefKind::Cite, "9"), None);
    assert_eq!(first(RefKind::Section, "3"), None);
}

#[test]
fn hints_label_what_resolves() {
    let pages = sample();
    let h = hints(&pages, 0..1, |_, r| r[1] < 190.0);
    let got: Vec<(RefKind, &str)> = h.iter().map(|h| (h.at.kind, h.at.num.as_str())).collect();
    // the caption's own "Figure 1:" and the equation's own "(1)" point at themselves; the last
    // line is off screen
    let want = [
        (RefKind::Figure, "2"),
        (RefKind::Cite, "2"),
        (RefKind::Cite, "3"),
        (RefKind::Equation, "1"),
    ];
    assert_eq!(got, want);
    assert_eq!(h.len(), 4);
}
