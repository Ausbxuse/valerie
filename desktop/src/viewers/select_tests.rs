//! Tests of `select`: the word under a point, a selection's text across lines, hyphens and
//! pages, and its boxes.

use super::super::words::{Line, PageWords, Word};
use super::*;

/// A page from lines of (y, [(x, word)]): every word 10 pt tall, 6 pt per char.
pub fn page(lines: &[(f32, &[(f32, &str)])]) -> PageWords {
    let mut p = PageWords {
        w: 600.0,
        h: 800.0,
        ..Default::default()
    };
    for (y, ws) in lines {
        let a = p.words.len();
        for (x, t) in ws.iter() {
            let r = [*x, *y, x + 6.0 * t.chars().count() as f32, y + 10.0];
            p.words.push(Word {
                r,
                text: t.to_string(),
            });
        }
        let b = p.words.len();
        let r = [ws[0].0, *y, p.words[b - 1].r[2], y + 10.0];
        p.lines.push(Line { r, words: a..b });
    }
    p
}

fn two() -> Vec<PageWords> {
    vec![
        page(&[
            (100.0, &[(50.0, "The"), (80.0, "spring's")]),
            (120.0, &[(50.0, "omega"), (90.0, "is")]),
            (140.0, &[(50.0, "con-")]),
            (160.0, &[(50.0, "stant.")]),
        ]),
        page(&[(100.0, &[(50.0, "Next"), (80.0, "page")])]),
    ]
}

#[test]
fn the_word_under_a_point() {
    let p = &two()[0];
    assert_eq!(word_at(p, 52.0, 105.0), Some(0));
    assert_eq!(word_at(p, 85.0, 105.0), Some(1));
    // right of a line's end: its last word; in a gap below a line: the nearer line
    assert_eq!(word_at(p, 400.0, 104.0), Some(1));
    assert_eq!(word_at(p, 60.0, 117.0), Some(2));
    assert_eq!(line_ends(p, 3), Some((2, 3)));
    assert_eq!(word_at(&PageWords::default(), 1.0, 1.0), None);
}

#[test]
fn text_joins_lines_and_hyphens() {
    let ps = two();
    let cases: &[(At, At, &str)] = &[
        ((0, 1), (0, 2), "spring's\nomega"),
        // backwards drags read the same
        ((0, 2), (0, 1), "spring's\nomega"),
        ((0, 0), (0, 3), "The spring's\nomega is"),
        // "con-" at a line's end and "stant." are one word
        ((0, 3), (0, 5), "is\nconstant."),
        ((0, 5), (1, 0), "stant.\nNext"),
        ((0, 0), (0, 0), "The"),
    ];
    for (a, b, want) in cases {
        assert_eq!(text(&ps, *a, *b), *want, "{a:?}..{b:?}");
    }
}

#[test]
fn boxes_per_line_run() {
    let ps = two();
    let r = rects(&ps[0], 0, (0, 1), (0, 2));
    // "spring's" 80..128, "omega" 50..80, each its line's height
    assert_eq!(
        r,
        vec![[80.0, 100.0, 128.0, 110.0], [50.0, 120.0, 80.0, 130.0]]
    );
    let r = rects(&ps[1], 1, (0, 4), (1, 0));
    assert_eq!(r, vec![[50.0, 100.0, 74.0, 110.0]]);
    assert!(rects(&ps[1], 1, (0, 0), (0, 3)).is_empty());
}

#[test]
fn excerpts_are_bounded() {
    use super::super::pdf_text::excerpt;
    assert_eq!(
        excerpt("  Title\n\n\n\nbody line  \n\u{c}", 100),
        "Title\n\nbody line"
    );
    let text: Vec<String> = (0..200).map(|i| format!("line {i} of the page")).collect();
    let e = excerpt(&text.join("\n"), 1500);
    assert!(
        e.chars().count() <= 1500 && e.ends_with("of the page…"),
        "{e}"
    );
    let e = excerpt(&"spring ".repeat(400), 100);
    assert!(e.chars().count() <= 100 && e.ends_with("spring…"), "{e}");
    assert_eq!(excerpt(&"é".repeat(300), 50).chars().count(), 50);
}
