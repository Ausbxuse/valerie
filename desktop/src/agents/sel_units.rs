//! The thread's selectable units and the copied text: a bubble is one unit, a reply's units are
//! its blocks (paragraphs, headings, list items, quotes; a code block's lines; a table's cells by
//! a tab, rows by a newline). Each unit's text is byte for byte what `prose_text` hit-tests.

use super::mouse_sel::{Selection, floor_char};
use super::prose::{Block, Span, blocks};
use super::steps::{Body, Row};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// a paragraph, heading or quote
    Text,
    /// a list item: items copy a newline apart
    Item,
    /// a code block, table or bubble: a triple click takes one line
    Lines,
}

/// A selectable unit: its index in the row, its plain text, its kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    pub ix: usize,
    pub text: String,
    pub kind: Kind,
}

fn joined(spans: &[Span]) -> String {
    spans.iter().map(|s| s.text.as_str()).collect()
}

/// A code block's lines as drawn (tabs as four spaces), and where each starts in their text.
pub fn code_lines(lines: &[String]) -> Vec<(usize, String)> {
    let mut at = 0;
    let shown = lines.iter().map(|l| l.replace('\t', "    "));
    shown
        .map(|l| {
            let base = at;
            at += l.len() + 1;
            (base, l)
        })
        .collect()
}

/// A table's cells as one text (a tab between cells, a newline between rows) and where each
/// cell starts in it.
pub fn table_text(head: &[Vec<Span>], rows: &[Vec<Vec<Span>>]) -> (String, Vec<Vec<usize>>) {
    let mut text = String::new();
    let mut bases = Vec::new();
    for (ri, row) in std::iter::once(head)
        .chain(rows.iter().map(Vec::as_slice))
        .enumerate()
    {
        if ri > 0 {
            text.push('\n');
        }
        let mut at = Vec::new();
        for (ci, cell) in row.iter().enumerate() {
            if ci > 0 {
                text.push('\t');
            }
            at.push(text.len());
            text.push_str(&joined(cell));
        }
        bases.push(at);
    }
    (text, bases)
}

/// Block `ix`'s unit, if it is selectable (not a rule).
pub fn block_unit(ix: usize, block: &Block) -> Option<Unit> {
    let (text, kind) = match block {
        Block::Para(s)
        | Block::Heading(_, s)
        | Block::Quote(_, s)
        | Block::Callout { spans: s, .. }
        | Block::Footnote { spans: s, .. } => (joined(s), Kind::Text),
        Block::Item { spans, .. } => (joined(spans), Kind::Item),
        Block::Code { lines, .. } | Block::Meta(lines) => {
            let lines: Vec<String> = code_lines(lines).into_iter().map(|l| l.1).collect();
            (lines.join("\n"), Kind::Lines)
        }
        Block::Table { head, rows, .. } => (table_text(head, rows).0, Kind::Lines),
        Block::Rule | Block::Image(_) | Block::Figure { .. } => return None,
    };
    Some(Unit { ix, text, kind })
}

/// A bubble's words: its text without the pictures' header.
pub fn bubble_text(text: &str) -> String {
    valerie_proto::images::attached_images(text).0
}

/// Row `row`'s units.
pub fn units(rows: &[Row], row: usize) -> Vec<Unit> {
    match rows.get(row).map(|r| &r.body) {
        Some(Body::Reply(md) | Body::Peer(_, md)) => {
            let all = blocks(md);
            all.iter()
                .enumerate()
                .filter_map(|(i, b)| block_unit(i, b))
                .collect()
        }
        Some(Body::User(t) | Body::Unsent(t, _)) => vec![Unit {
            ix: 0,
            text: bubble_text(t),
            kind: Kind::Lines,
        }],
        _ => Vec::new(),
    }
}

/// The selection's text: units apart by a blank line, list items by a newline.
pub fn copy_text(rows: &[Row], sel: &Selection) -> String {
    let (a, b) = sel.ordered();
    let mut out = String::new();
    let mut prev: Option<(usize, Kind)> = None;
    for row in a.row..=b.row.min(rows.len().saturating_sub(1)) {
        for u in units(rows, row) {
            let Some(r) = sel.in_unit(row, u.ix, u.text.len()) else {
                continue;
            };
            let (s, e) = (floor_char(&u.text, r.start), floor_char(&u.text, r.end));
            if let Some((p_row, p_kind)) = prev {
                let tight = p_row == row && u.kind == Kind::Item && p_kind == Kind::Item;
                out.push_str(if tight { "\n" } else { "\n\n" });
            }
            out.push_str(&u.text[s..e]);
            prev = Some((row, u.kind));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::mouse_sel::Pos;
    use super::*;

    fn rows() -> Vec<Row> {
        let row = |key: &str, body| Row {
            key: key.into(),
            body,
        };
        let md = "Intro **para** here.\n\n- one\n- two\n\n```rust\nfn a() {}\n\tb();\n```\n\n| a | b |\n|---|---|\n| c | d |";
        vec![
            row("u", Body::User("fix it\nnow".into())),
            row("r", Body::Reply(md.into())),
            row("s", Body::Reply("Next reply.".into())),
        ]
    }

    fn p(row: usize, unit: usize, off: usize) -> Pos {
        Pos { row, unit, off }
    }

    #[test]
    fn units_of_a_reply_and_a_bubble() {
        let rows = rows();
        let u = units(&rows, 1);
        let texts: Vec<_> = u.iter().map(|u| (u.ix, u.text.as_str())).collect();
        let code = "fn a() {}\n    b();";
        assert_eq!(
            texts,
            [
                (0, "Intro para here."),
                (1, "one"),
                (2, "two"),
                (3, code),
                (4, "a\tb\nc\td")
            ]
        );
        assert_eq!(units(&rows, 0)[0].text, "fix it\nnow");
        assert_eq!(
            code_lines(&["x".into(), "\ty".into()])[1],
            (2, "    y".into())
        );
    }

    #[test]
    fn copies_across_units_and_rows() {
        let rows = rows();
        let sel = Selection::at(p(1, 0, 6), p(1, 3, 12));
        assert_eq!(
            copy_text(&rows, &sel),
            "para here.\n\none\ntwo\n\nfn a() {}\n  "
        );
        // backwards, from the next reply into the bubble's second line
        let sel = Selection::at(p(2, 0, 4), p(0, 0, 7));
        let all =
            "now\n\nIntro para here.\n\none\ntwo\n\nfn a() {}\n    b();\n\na\tb\nc\td\n\nNext";
        assert_eq!(copy_text(&rows, &sel), all);
        assert_eq!(copy_text(&rows, &Selection::at(p(1, 4, 2), p(1, 4, 2))), "");
        assert_eq!(
            copy_text(&rows, &Selection::at(p(1, 4, 4), p(1, 4, 7))),
            "c\td"
        );
    }
}
