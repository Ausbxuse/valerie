//! The picker's rows drawn in iter-864's look: whole 24 px rows of a kind icon, the name, the
//! detail dim, the trail quiet at the end, matched letters in the accent; the selected row on
//! its pill.

use std::ops::Range;

use gpui::{Div, FontWeight, HighlightStyle, Hsla, SharedString, StyledText, div, prelude::*, px};

use super::item::{Item, Kind, Tone};
use super::rank::Query;
use super::sheet::chip_colour;
use super::state::Picker;
use crate::fonts;
use crate::icons::icon;
use crate::theme::{Theme, size};

/// "no matches" in place of the rows when none match.
pub fn empty(p: &Picker, t: &Theme) -> Option<Div> {
    p.ranked.rows.is_empty().then(|| {
        div()
            .h(px(size::PICK_ROW()))
            .flex()
            .items_center()
            .px(px(size::PICK_ROW_X()))
            .font_family(fonts::SANS)
            .text_size(px(size::SMALL().0))
            .text_color(t.text_3)
            .child("no matches")
    })
}

/// The rows on screen, the selected one on its pill.
pub fn rows(p: &Picker, t: &Theme) -> Vec<Div> {
    let mut q = Query::new(&p.query);
    let end = (p.top + p.rows).min(p.ranked.rows.len());
    (p.top..end)
        .map(|r| {
            let it = &p.items[p.ranked.rows[r]];
            row(it, &q.hits(it), r == p.sel, p.marked(it), t)
        })
        .collect()
}

fn row(it: &Item, hits: &[usize], on: bool, checked: bool, t: &Theme) -> Div {
    let n = it.label.chars().count();
    let label_hits: Vec<usize> = hits.iter().copied().filter(|&h| h < n).collect();
    let detail_hits: Vec<usize> = hits
        .iter()
        .filter(|&&h| h >= n + 2)
        .map(|h| h - n - 2)
        .collect();
    let trail = match it.trail.chars().count() {
        1 => chip_colour(it.trail.chars().next().unwrap_or(' '), t),
        _ => t.text_2,
    };
    div()
        .h(px(size::PICK_ROW()))
        .flex_none()
        .flex()
        .items_center()
        .mx(px(size::PICK_PAD()))
        .px(px(size::PICK_ROW_X() - size::PICK_PAD()))
        .rounded(px(size::PICK_CHIP_RADIUS()))
        .when(on, |d| d.bg(t.pick_sel))
        .when(checked, |d| d.border_l_2().border_color(t.accent))
        .whitespace_nowrap()
        .overflow_hidden()
        .child(
            icon(it.kind.icon())
                .size(px(size::PICK_ICON()))
                .mr(px(size::PICK_PAD()))
                .text_color(icon_colour(it, t)),
        )
        .child(
            div()
                .flex_none()
                .min_w(px(size::PICK_NAME_COLS * size::PICK_CELL()))
                .pr(px(2.0 * size::PICK_CELL()))
                .child(marked(&it.label, &label_hits, t)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_color(if on && t.dark { t.text_2 } else { t.text_3 })
                .child(marked(&it.detail, &detail_hits, t)),
        )
        .child(
            div()
                .flex_none()
                .ml(px(size::PICK_ROW_X()))
                .text_color(trail)
                .child(it.trail.clone()),
        )
}

fn icon_colour(it: &Item, t: &Theme) -> Hsla {
    match (it.kind, it.tone) {
        (Kind::Agent, Tone::Work) => t.mark_work,
        (Kind::Agent, Tone::Asks) => t.mark_need,
        (Kind::Column | Kind::Window, _) => t.blue,
        (Kind::Diagnostic, Tone::Error) => t.red,
        (Kind::Diagnostic, Tone::Warn) => t.yellow,
        (Kind::Action, _) => t.accent,
        (Kind::File, _) if is_code(&it.label) => t.yellow,
        _ => t.text_3,
    }
}

fn is_code(path: &str) -> bool {
    let ext = path.rsplit_once('.').map_or("", |(_, e)| e);
    let code = [
        "rs", "py", "lua", "nix", "js", "ts", "tsx", "c", "h", "cpp", "go", "sh", "kt",
    ];
    code.contains(&ext)
}

/// `text` with the chars at `hits` (char indices) in the accent, a little heavier.
pub fn marked(text: &str, hits: &[usize], t: &Theme) -> StyledText {
    let style = HighlightStyle {
        color: Some(t.accent),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    let runs = byte_ranges(text, hits)
        .into_iter()
        .map(|r| (r, style))
        .collect::<Vec<_>>();
    StyledText::new(SharedString::from(text.to_string())).with_highlights(runs)
}

/// Char indices as byte ranges, neighbours merged.
pub fn byte_ranges(text: &str, hits: &[usize]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, (at, c)) in text.char_indices().enumerate() {
        if !hits.contains(&i) {
            continue;
        }
        match out.last_mut() {
            Some(r) if r.end == at => r.end = at + c.len_utf8(),
            _ => out.push(at..at + c.len_utf8()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hits_become_merged_byte_ranges() {
        assert_eq!(byte_ranges("main.rs", &[0, 1, 5]), [0..2, 5..6]);
        assert_eq!(byte_ranges("é-x", &[0, 2]), [0..2, 3..4]);
        assert!(byte_ranges("abc", &[]).is_empty());
    }
}
