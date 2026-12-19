//! Tests of `prose`: Markdown to blocks, spans' styles, the gaps between blocks.

use super::{Block, Marker, blocks, gap};
use crate::theme::size::cp;

/// A block as one short line: "p: text", "h2: text", "li2 1.: text", "q1: text", "code rs: 2", "hr".
fn shape(md: &str) -> Vec<String> {
    let text = |s: &[super::Span]| s.iter().map(|s| s.text.as_str()).collect::<String>();
    let one = |b: Block| match b {
        Block::Para(s) => format!("p: {}", text(&s)),
        Block::Meta(lines) => format!("meta: {}", lines.len()),
        Block::Figure { kind, .. } => format!("fig {kind:?}"),
        Block::Heading(l, s) => format!("h{l}: {}", text(&s)),
        Block::Item {
            depth,
            marker,
            spans,
            panel,
            ..
        } => {
            let on = match panel {
                Some((k, last)) => format!(" {k:?}{}", if last { "$" } else { "" }),
                None => String::new(),
            };
            let m = match marker {
                Marker::Bullet => "•".to_string(),
                Marker::Number(n) => format!("{n}."),
                Marker::None => "_".to_string(),
                Marker::Task(done) => if done { "[x]" } else { "[ ]" }.to_string(),
            };
            format!("li{depth} {m}{on}: {}", text(&spans))
        }
        Block::Quote(d, s) => format!("q{d}: {}", text(&s)),
        Block::Code { lang, lines } => format!("code {lang}: {}", lines.len()),
        Block::Rule => "hr".into(),
        Block::Image(p) => format!("img {}: {}", p.src, p.alt),
        Block::Table { head, rows, .. } => {
            let row = |r: &Vec<Vec<super::Span>>| r.iter().map(|c| text(c)).collect::<Vec<_>>();
            let body: Vec<String> = rows.iter().map(|r| row(r).join("|")).collect();
            format!("table {} / {}", row(&head).join("|"), body.join(" / "))
        }
        Block::Callout {
            kind,
            spans,
            head,
            last,
        } => {
            let ends = format!(
                "{}{}",
                if head { "^" } else { "" },
                if last { "$" } else { "" }
            );
            format!("callout {kind:?}{ends}: {}", text(&spans))
        }
        Block::Footnote {
            label,
            spans,
            first,
        } => {
            let rule = if first { "—" } else { "" };
            let label = label.unwrap_or_default();
            format!("fn{rule} {label}: {}", text(&spans))
        }
    };
    blocks(md).into_iter().map(one).collect()
}

#[test]
fn markdown_to_blocks() {
    let cases: &[(&str, &[&str])] = &[
        ("one\ntwo\n\nthree", &["p: one two", "p: three"]),
        ("# A\n## B\n### C", &["h1: A", "h2: B", "h3: C"]),
        (
            "- a\n- b\n  - c\n- d",
            &["li1 •: a", "li1 •: b", "li2 •: c", "li1 •: d"],
        ),
        ("3. x\n4. y", &["li1 3.: x", "li1 4.: y"]),
        (
            "1. x\n\n   more\n2. y",
            &["li1 1.: x", "li1 _: more", "li1 2.: y"],
        ),
        ("> a\n>\n> b", &["q1: a", "q1: b"]),
        (
            "```rust\nfn a() {}\nlet b;\n```\nafter",
            &["code rust: 2", "p: after"],
        ),
        ("a\n\n---\n\nb", &["p: a", "hr", "p: b"]),
        ("- [x] done", &["li1 [x]: done"]),
        (
            "- [ ] open\n  - [x] nested\n\n- [ ] loose",
            &["li1 [ ]: open", "li2 [x]: nested", "li1 [ ]: loose"],
        ),
        ("", &[]),
    ];
    for (md, want) in cases {
        assert_eq!(shape(md), *want, "{md:?}");
    }
}

#[test]
fn inline_styles() {
    let Some(Block::Para(spans)) = blocks("a **b** *c* `d` [e](http://x) ~~f~~").pop() else {
        panic!("a paragraph");
    };
    let got: Vec<(String, String)> = spans
        .into_iter()
        .map(|s| {
            let st = &s.style;
            let flags = [
                (st.bold, "b"),
                (st.italic, "i"),
                (st.code, "c"),
                (st.strike, "s"),
            ];
            let mut tag: String = flags.iter().filter(|f| f.0).map(|f| f.1).collect();
            if let Some(url) = &st.link {
                tag.push_str(url);
            }
            (s.text, tag)
        })
        .collect();
    let want = [
        ("a ", ""),
        ("b", "b"),
        (" ", ""),
        ("c", "i"),
        (" ", ""),
        ("d", "c"),
        (" ", ""),
        ("e", "http://x"),
        (" ", ""),
        ("f", "s"),
    ];
    let want: Vec<(String, String)> = want
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    assert_eq!(got, want);
}

#[test]
fn gaps() {
    let p = Block::Para(Vec::new());
    let h = Block::Heading(2, Vec::new());
    let li = Block::Item {
        depth: 1,
        marker: Marker::Bullet,
        spans: Vec::new(),
        first: false,
        panel: None,
    };
    let code = Block::Code {
        lang: String::new(),
        lines: Vec::new(),
    };
    let cases = [
        (None, &p, 0.0),
        (Some(&p), &p, 16.0),
        (Some(&p), &h, 16.0),
        (Some(&h), &p, 8.0),
        (Some(&li), &li, 0.0),
        (Some(&li), &p, 8.0),
        (Some(&p), &code, 16.0),
        (Some(&code), &p, 4.0),
        (Some(&p), &Block::Rule, 28.0),
    ];
    for (prev, cur, css) in cases {
        assert_eq!(gap(prev, cur), cp(css), "{prev:?} → {cur:?}");
    }
}

#[test]
fn pipe_tables_are_tables_not_raw_text() {
    let md =
        "Before.\n\n| Damping | Frames |\n|---|--:|\n| **0.10** | 42 |\n| `0.20` | 21 |\n\nAfter.";
    assert_eq!(
        shape(md),
        [
            "p: Before.",
            "table Damping|Frames / 0.10|42 / 0.20|21",
            "p: After."
        ]
    );
    let Block::Table { align, rows, .. } = &blocks(md)[1] else {
        panic!()
    };
    assert_eq!(align, &[super::Align::None, super::Align::Right]);
    assert!(rows[0][0][0].style.bold && rows[1][0][0].style.code);
}

#[test]
fn a_list_after_a_list_is_set_apart() {
    let all = blocks("1. one\n2. two\n\n- a\n- b\n   - deep");
    let gaps: Vec<f32> = all
        .iter()
        .enumerate()
        .map(|(i, b)| gap(i.checked_sub(1).map(|j| &all[j]), b))
        .collect();
    assert_eq!(gaps, [0.0, 0.0, cp(8.0), 0.0, 0.0]);
}

#[test]
fn callouts_and_footnotes() {
    let cases: &[(&str, &[&str])] = &[
        (
            "> [!NOTE]\n> Read this.\n>\n> And this.\n\nafter",
            &[
                "callout Note^: Note",
                "callout Note: Read this.",
                "callout Note$: And this.",
                "p: after",
            ],
        ),
        (
            "> [!WARNING]\n> Hot.",
            &["callout Warning^: Warning", "callout Warning$: Hot."],
        ),
        ("> [!CAUTION]", &["callout Caution^$: Caution"]),
        ("> plain\n> > deeper", &["q1: plain", "q2: deeper"]),
        ("> [!BOGUS]\n> x", &["q1: [!BOGUS] x"]),
        (
            "> [!TIP]\n> - one\n> - two\n\nafter",
            &[
                "callout Tip^: Tip",
                "li1 • Tip: one",
                "li1 • Tip$: two",
                "p: after",
            ],
        ),
        (
            "Fact[^1] and[^note].\n\n[^1]: First.\n[^note]: Second.\n\n    More.",
            &[
                "p: Fact¹ and[note].",
                "fn— 1: First.",
                "fn note: Second.",
                "fn : More.",
            ],
        ),
    ];
    for (md, want) in cases {
        assert_eq!(shape(md), *want, "{md:?}");
    }
    let Some(Block::Para(spans)) = blocks("a[^2]\n\n[^2]: b").into_iter().next() else {
        panic!("a paragraph");
    };
    assert!(spans[1].style.foot && !spans[0].style.foot);
}

#[test]
fn callout_and_footnote_gaps() {
    let all = blocks("p\n\n> [!TIP]\n> a\n\nq\n\n[^1]: x\n[^2]: y");
    let gaps: Vec<f32> = all
        .iter()
        .enumerate()
        .map(|(i, b)| gap(i.checked_sub(1).map(|j| &all[j]), b))
        .collect();
    assert_eq!(gaps, [0.0, cp(16.0), 0.0, cp(16.0), cp(16.0), cp(4.0)]);
}
