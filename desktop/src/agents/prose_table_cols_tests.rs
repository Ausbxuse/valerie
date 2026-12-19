//! The column widths laid out by taffy (gpui's layout engine) with the cells' flex terms, at the
//! agent column's widths: the table fits, its long column wraps, the short ones keep their text
//! whole, and it never runs past the column unless its words alone are wider (then it pans).

use taffy::prelude::*;

use super::*;
use crate::theme::size::REPLY_FONT;

fn cell(t: &str) -> Vec<Span> {
    vec![Span {
        text: t.into(),
        style: Default::default(),
    }]
}

fn table(rows: &[&[&str]]) -> Vec<Vec<Vec<Span>>> {
    rows.iter()
        .map(|r| r.iter().map(|t| cell(t)).collect())
        .collect()
}

/// The user's table (12-16): five columns, the fourth a sentence or two a row.
fn ideas() -> Vec<Vec<Vec<Span>>> {
    let long = [
        "The reply's tables size their columns once and every row keeps to them, so nothing runs past the edge.",
        "Shown as a chip under the composer; it opens the file's diff on a click.",
        "Kept per agent; a restart reads it back from the transcript.",
        "Not yet: the picker lists recent folders but not the agents that worked in them.",
        "Drawn by the server's status line, which the bars read every second.",
        "Half done: the keys exist but the sheet has no row for them.",
        "Each reply's code blocks pan sideways on their own; the thread stays put.",
        "Missing: a long table runs past the column and is clipped mid-word.",
    ];
    let mut rows: Vec<Vec<&str>> = vec![vec!["#", "Idea", "Ora has", "In valerie", "My pick"]];
    for (i, l) in long.iter().enumerate() {
        let n = ["1", "2", "3", "4", "5", "6", "7", "8"][i];
        rows.push(vec![
            n,
            "Fit tables",
            "yes",
            l,
            if i % 2 == 0 { "do it" } else { "later" },
        ]);
    }
    let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
    table(&rows)
}

/// Each column's width in a row `width` px wide, as taffy lays the cells' flex terms out.
fn laid(widths: &[Width], width: f32) -> Vec<f32> {
    let mut tree: TaffyTree<()> = TaffyTree::new();
    let cells: Vec<NodeId> = widths
        .iter()
        .map(|w| {
            let style = Style {
                flex_basis: length(w.most),
                flex_grow: 1.0,
                flex_shrink: w.shrink,
                min_size: Size {
                    width: length(w.least),
                    height: auto(),
                },
                ..Default::default()
            };
            tree.new_leaf(style).unwrap()
        })
        .collect();
    let row = Style {
        display: Display::Flex,
        size: Size {
            width: length(width.max(least(widths))),
            height: auto(),
        },
        ..Default::default()
    };
    let row = tree.new_with_children(row, &cells).unwrap();
    tree.compute_layout(row, Size::MAX_CONTENT).unwrap();
    cells
        .iter()
        .map(|c| tree.layout(*c).unwrap().size.width)
        .collect()
}

/// gpui rounds its layout to whole px (`enable_rounding`), as this tree does.
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 0.5
}

const HALF: f32 = 560.0;
const FULL: f32 = 1180.0;

#[test]
fn the_ideas_table_fits_the_column_its_long_column_wrapping() {
    let w = widths(&ideas(), REPLY_FONT());
    for width in [HALF, FULL] {
        let got = laid(&w, width);
        let total: f32 = got.iter().sum();
        assert!(near(total, width), "fills {width}: {total} {got:?}");
        for (c, (g, w)) in got.iter().zip(&w).enumerate() {
            assert!(
                *g >= w.least,
                "column {c} under its longest word at {width}"
            );
        }
        assert!(
            got[3] > got[1] && got[3] > got[4],
            "the room goes to the long column"
        );
    }
    // half the window: only the long column gives way, and wraps
    let half = laid(&w, HALF);
    assert!(half[3] < w[3].most, "the long column wraps: {half:?}");
    for c in [0, 1, 2, 4] {
        assert!(
            near(half[c], w[c].most),
            "column {c} keeps its text whole: {half:?}"
        );
    }
    // the whole window: every cell on one line, the slack shared
    let full = laid(&w, FULL);
    assert!(full.iter().zip(&w).all(|(g, w)| *g >= w.most), "{full:?}");
}

#[test]
fn a_table_with_room_spreads_the_slack_evenly() {
    let w = widths(&table(&[&["a", "b"], &["one", "two words"]]), REPLY_FONT());
    let got = laid(&w, FULL);
    let extra = (FULL - w[0].most - w[1].most) / 2.0;
    assert!(near(got[0], w[0].most + extra), "{got:?}");
    assert!(near(got[1], w[1].most + extra), "{got:?}");
}

#[test]
fn a_table_wider_than_its_words_allow_keeps_them_and_pans() {
    let row: Vec<String> = (0..12)
        .map(|i| format!("{}", 1_000_000_007_u64 * (i + 1)))
        .collect();
    let head: Vec<String> = (0..12).map(|i| format!("col{i}")).collect();
    let (row, head): (Vec<&str>, Vec<&str>) = (
        row.iter().map(String::as_str).collect(),
        head.iter().map(String::as_str).collect(),
    );
    let w = widths(&table(&[&head, &row, &row]), REPLY_FONT());
    assert!(least(&w) > HALF, "too wide for the half column");
    let got = laid(&w, HALF);
    for (g, w) in got.iter().zip(&w) {
        assert!(
            near(*g, w.least),
            "a number is never broken: {g} {}",
            w.least
        );
    }
    let fits = laid(&w, 4000.0);
    assert!(
        fits.iter().zip(&w).all(|(g, w)| *g >= w.most),
        "with room, whole"
    );
}

#[test]
fn a_short_cell_is_whole_and_a_long_word_may_break() {
    let path = "desktop/src/agents/prose_table_cols_tests.rs:42:7";
    let w = widths(
        &table(&[&["When", "Where"], &["22:24–22:39", path]]),
        REPLY_FONT(),
    );
    // before the faces load: TABLE_GLYPH_EM a glyph, and the shaping room
    let glyph = REPLY_FONT() * (TABLE_GLYPH_EM + SHAPING_EM);
    let sides = 2.0 * cp(12.0);
    assert_eq!(
        w[0].least,
        (11.0 * glyph + sides).ceil(),
        "22:24–22:39 whole"
    );
    let path_room = (LONGEST_WORD * REPLY_FONT() * TABLE_GLYPH_EM + sides).ceil();
    assert_eq!(w[1].least, path_room, "a path breaks");
}
