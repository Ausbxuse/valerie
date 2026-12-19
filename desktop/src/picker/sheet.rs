//! The picker sheet drawn in iter-864's look: a near-opaque sheet centred over the window, the
//! prompt band (a tag naming the scope, the query and its caret, the counts) and the prefix
//! legend under the rows.

use gpui::{Div, FontWeight, Hsla, div, prelude::*, px};

use super::item::{Kind, LEGEND};
use super::state::Picker;
use crate::fonts;
use crate::theme::{Theme, shadows, size};

/// The sheet's width and how many rows it holds, in an `area_w` × `area_h` window area: at
/// most `PICK_W` wide and `PICK_H` of the area high, as tall as `items` rows when fewer fit;
/// room kept for the legend's `legend` lines.
pub fn fit(area_w: f32, area_h: f32, items: usize, legend: usize) -> (f32, usize) {
    let m = size::PICK_MARGIN();
    let w = (area_w - 2.0 * m)
        .min(size::PICK_W())
        .max(200.0_f32.min(area_w));
    let h = (area_h * size::PICK_H).min(area_h - 2.0 * m);
    let chrome = size::PICK_HEAD() + legend as f32 * size::PICK_ROW() + 2.0 * size::PICK_LIST_PAD();
    let room = (((h - chrome) / size::PICK_ROW()).floor() as usize).max(1);
    (w.floor(), items.clamp(1, room))
}

/// How many lines the legend under the rows takes in a sheet `w` wide: one when its words fit,
/// as iter-864's; the full prefix list wraps onto a second.
pub fn legend_lines(scope: Option<Kind>, w: f32) -> usize {
    let pair = |what: &str| {
        size::PICK_FONT() + 10.0 + size::cp(12.0) + what.len() as f32 * size::CAPTION().0 * 0.55
    };
    let words: f32 = match scope {
        Some(k) => pair(k.title()) + 24.0 * size::CAPTION().0 * 0.55,
        None => LEGEND.iter().map(|(_, what)| pair(what)).sum::<f32>(),
    };
    let end = 20.0 * size::CAPTION().0 * 0.55;
    if words + end <= w - 2.0 * size::PICK_ROW_X() {
        1
    } else {
        2
    }
}

/// The sheet with a past session's preview: the navigator's width, every row that fits.
pub fn fit_wide(area_w: f32, area_h: f32) -> (f32, usize) {
    let (w, _) = wide(area_w, area_h);
    (w, fit(area_w, area_h, usize::MAX, 2).1)
}

/// The rows (`rows` high) and a preview column beside them, the rows their share of `w`.
pub fn beside(list: Div, preview: Div, w: f32, rows: usize) -> Div {
    let h = rows as f32 * size::PICK_ROW() + 2.0 * size::PICK_LIST_PAD();
    div()
        .flex()
        .h(px(h))
        .child(list.flex_none().w(px((w * size::PICK_LIST_SHARE).floor())))
        .child(preview)
}

/// The preview column beside the rows: a hairline on its left, small quiet text.
pub fn side(t: &Theme) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .p(px(size::PICK_ROW_X()))
        .border_l_1()
        .border_color(t.line)
        .text_size(px(size::CAPTION().0))
        .text_color(t.text_2)
}

/// The navigator's wider sheet: at most `PICK_W_NAV` wide and `PICK_H` of the area high.
pub fn wide(area_w: f32, area_h: f32) -> (f32, f32) {
    let m = size::PICK_MARGIN();
    let w = (area_w - 2.0 * m)
        .min(size::PICK_W_NAV())
        .max(200.0_f32.min(area_w));
    let h = (area_h * size::PICK_H)
        .min(area_h - 2.0 * m)
        .max(120.0_f32.min(area_h));
    (w.floor(), h.floor())
}

/// The sheet's surface: the page colour at near full opacity, a hairline, the sheets' lift.
pub fn surface(t: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(size::PICK_RADIUS()))
        .bg(t.pick_sheet)
        .border_1()
        .border_color(t.text.opacity(if t.dark { 0.12 } else { 0.10 }))
        .shadow(shadows(&t.lift))
        .text_size(px(size::PICK_FONT()))
        .line_height(px(size::PICK_ROW()))
        .text_color(t.text)
}

/// A prefix's colour: actions the accent, agents yellow, columns blue, files quiet.
pub fn chip_colour(c: char, t: &Theme) -> Hsla {
    match c {
        '>' => t.accent,
        '@' => t.yellow,
        '#' => t.blue,
        _ => t.text_2,
    }
}

/// The quiet pill naming the picker, or the scope in its kind's colour.
fn tag(scope: Option<Kind>, word: Option<&'static str>, t: &Theme) -> Div {
    let (word, fg, bg) = match scope {
        _ if let Some(w) = word => (w, t.text_2, t.line),
        Some(k) => {
            let c = chip_colour(k.prefix(), t);
            (k.title(), c, c.opacity(0.16))
        }
        None => ("anything", t.text_2, t.line),
    };
    div()
        .flex_none()
        .h(px(size::PICK_TAG_H()))
        .px(px(size::PICK_PAD()))
        .flex()
        .items_center()
        .rounded(px(size::PICK_CHIP_RADIUS()))
        .bg(bg)
        .text_color(fg)
        .font_family(fonts::SANS)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(size::CAPTION().0))
        .child(word)
}

/// The prompt band: the tag, the query with a steady bar caret, matched / total at the end, a
/// hairline under it; `word` names the sheet in its tag instead of the query's scope (a field).
/// `alone`: the band is the whole sheet (a rename, as iter-864's `prompt_sheet`): no count, no
/// hairline.
pub fn prompt(p: &Picker, (word, alone): (Option<&'static str>, bool), t: &Theme) -> Div {
    let scope = p.scope().filter(|_| word.is_none());
    let (before, after) = p.query.split_at(p.caret.min(p.query.len()));
    let (lead, before) = match scope.filter(|_| !before.is_empty()) {
        Some(k) => (Some(k.prefix()), &before[1..]),
        None => (None, before),
    };
    let caret = div()
        .flex_none()
        .w(px(size::PICK_CARET))
        .h(px(size::PICK_UI() + 3.0))
        .bg(t.text);
    let query = div()
        .ml(px(size::cp(12.0)))
        .flex()
        .items_center()
        .min_w_0()
        .overflow_hidden()
        .text_size(px(size::PICK_UI()))
        .children(lead.map(|c| {
            div()
                .text_color(chip_colour(c, t))
                .mr(px(4.0))
                .child(c.to_string())
        }))
        .child(selected(before, p.all, t))
        .child(caret)
        .child(after.to_string());
    let counts = div()
        .flex_none()
        .flex()
        .pl(px(size::PICK_ROW_X()))
        .text_size(px(size::CAPTION().0))
        .text_color(t.text_3)
        .child(
            div()
                .text_color(t.text_2)
                .child(p.ranked.matched.to_string()),
        )
        .child(format!(" / {}", p.ranked.total))
        .when(!p.marks.is_empty(), |d| {
            d.child(format!(" · {} marked", p.marks.len()))
        });
    div()
        .h(px(size::PICK_HEAD()))
        .flex_none()
        .flex()
        .items_center()
        .pl(px(size::PICK_PAD() + 4.0))
        .pr(px(size::PICK_ROW_X()))
        .when(!alone, |d| d.border_b_1().border_color(t.line))
        .whitespace_nowrap()
        .child(tag(scope, word, t))
        .child(query)
        .child(div().flex_1())
        .when(!alone, |d| d.child(counts))
}

/// The query before the caret, on the selection ground while it is all selected.
fn selected(text: &str, all: bool, t: &Theme) -> Div {
    div().when(all, |d| d.bg(t.sel)).child(text.to_string())
}

/// A prefix on its chip, in its kind's colour (`on`: the one in use, lit).
fn chip(c: char, on: bool, t: &Theme) -> Div {
    let col = chip_colour(c, t);
    let (off, lit) = t.pick_chip;
    div()
        .flex_none()
        .min_w(px(size::PICK_FONT() + 6.0))
        .h(px(size::PICK_FONT() + 4.0))
        .px(px(3.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size::PICK_CHIP_RADIUS()))
        .bg(col.opacity(if on { lit } else { off }))
        .text_color(col)
        .font_family(fonts::MONO)
        .child(c.to_string())
}

/// The footer: each prefix on a chip and what it narrows to; narrowed, the one in use and how
/// to widen.
pub fn legend(scope: Option<Kind>, t: &Theme) -> Div {
    let pair = |c: char, on: bool, what: String| {
        div()
            .h(px(size::PICK_ROW()))
            .mr(px(size::cp(12.0)))
            .flex()
            .items_center()
            .gap(px(4.0))
            .whitespace_nowrap()
            .child(chip(c, on, t))
            .child(what)
    };
    // the prefixes wrap onto a second line when the sheet is too narrow for them all
    let mut band = div()
        .min_h(px(size::PICK_ROW()))
        .flex_none()
        .flex()
        .flex_wrap()
        .items_center()
        .px(px(size::PICK_ROW_X()))
        .border_t_1()
        .border_color(t.line)
        .overflow_hidden()
        .font_family(fonts::SANS)
        .text_size(px(size::CAPTION().0))
        .text_color(t.text_3);
    let end_text = match scope {
        Some(k) => {
            let was = if k == Kind::Action {
                ": this was Ctrl-Shift-p"
            } else {
                ""
            };
            band = band.child(pair(k.prefix(), true, format!("{}{was}", k.title())));
            "Backspace widens"
        }
        None => {
            for (c, what) in LEGEND {
                band = band.child(pair(c, false, what.to_string()));
            }
            "Alt-p · Enter goes"
        }
    };
    let end = div()
        .h(px(size::PICK_ROW()))
        .flex()
        .items_center()
        .whitespace_nowrap();
    band.child(div().flex_1()).child(end.child(end_text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sheet_fits_its_rows_and_the_area() {
        assert_eq!(fit(1100.0, 700.0, 3, 2), (608.0, 3));
        // iter-864's 614 px sheet in a 900 px window: 29 rows under a one-line legend, 28 under two
        assert_eq!(fit(1400.0, 872.0, 5000, 1).1, 29);
        assert_eq!(fit(1400.0, 872.0, 5000, 2).1, 28);
        assert_eq!(fit(400.0, 700.0, 3, 2).0, 361.0);
        assert_eq!(legend_lines(Some(Kind::Action), 608.0), 1);
        assert_eq!(legend_lines(None, 608.0), 2);
    }
}
