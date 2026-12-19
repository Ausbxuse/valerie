//! Emoji joining: skin tones and ZWJ sequences into their first cell, flags and plain text untouched.

use super::*;
use gpui::black;

fn cells(parts: &[&str]) -> Vec<Option<Glyph>> {
    let mut row = Vec::new();
    for p in parts {
        let wide = p.chars().next().is_some_and(|c| c as u32 >= 0x1f000);
        row.push(Some(Glyph {
            text: (*p).to_string(),
            fg: black(),
            bg: None,
            flags: if wide {
                Flags::WIDE_CHAR
            } else {
                Flags::empty()
            },
        }));
        if wide {
            row.push(None);
        }
    }
    row
}

fn texts(row: &[Option<Glyph>]) -> Vec<String> {
    let shown = row
        .iter()
        .map(|g| g.as_ref().map_or("_", |g| g.text.as_str()));
    shown.map(str::to_string).collect()
}

#[test]
fn joins_what_the_emulator_split() {
    let table: &[(&[&str], &[&str])] = &[
        (&["👍", "🏽", "a"], &["👍🏽", "_", "_", "_", "a"]),
        (
            &["👨\u{200d}", "👩\u{200d}", "👧"],
            &["👨\u{200d}👩\u{200d}👧", "_", "_", "_", "_", "_"],
        ),
        (
            &["👩", "🏽\u{200d}", "💻"],
            &["👩🏽\u{200d}💻", "_", "_", "_", "_", "_"],
        ),
        (&["👍", "👍"], &["👍", "_", "👍", "_"]),
        (&["🇫🇷", "x"], &["🇫🇷", "_", "x"]),
        (&["a", "🏽"], &["a", "🏽", "_"]),
    ];
    for (input, want) in table {
        let mut row = cells(input);
        join_clusters(&mut row);
        assert_eq!(texts(&row), *want, "{input:?}");
    }
}
