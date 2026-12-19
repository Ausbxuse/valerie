//! The completion floats drawn (iter-864's zed-editor option A, compm2): a square opaque menu with a hairline and a soft lift, rows edge to edge, a kind tile flush left, the label's first letter on the typed keyword's; placed by cmp_place.rs.

use gpui::{
    AnyElement, Div, FontWeight, HighlightStyle, Hsla, SharedString, StyledText, div, prelude::*,
    px,
};

use super::cmp::{Item, MENU_ROWS, Menu};
use super::cmp_text::match_ranges;
use crate::fonts;
use crate::theme::decor::{self as dc, Pal};
use crate::theme::{Theme, shadows, size as sz};

/// Where the floats may go, in the page's px: the keyword's x, the caret line's top and bottom,
/// and the room (left, right, bottom).
pub struct Anchor {
    pub x: f32,
    pub top: f32,
    pub bottom: f32,
    pub room: (f32, f32, f32),
}

/// The menu's size and columns: width, height, label and detail columns in cells, scrolls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuBox {
    pub w: f32,
    pub h: f32,
    pub label_w: usize,
    pub detail_w: usize,
    pub scrolls: bool,
}

/// The label column's x from the menu's left edge (past its 1 px hairline).
pub fn label_x(icons: bool) -> f32 {
    1.0 + if icons {
        dc::CMP().row + dc::CMP().gap
    } else {
        dc::CMP().end
    }
}

/// A kind's icon and colour (iter-864's kind_icon; no green: Copilot in the second ink).
fn kind(name: &str, t: &Theme) -> (&'static str, Hsla) {
    let s = t.syntax();
    match name {
        "Function" | "Method" | "Constructor" => ("k-fn", s.function),
        "Variable" | "Reference" | "TypeParameter" => ("k-var", t.blue),
        "Field" | "Property" => ("k-field", t.blue),
        "Class" | "Struct" | "Interface" => ("k-class", s.ty),
        "Enum" => ("k-enum", s.ty),
        "Module" => ("braces", s.ty),
        "Keyword" | "Operator" => ("k-key", s.keyword),
        "Snippet" => ("k-snippet", t.purple),
        "Constant" | "Value" | "EnumMember" | "Unit" => ("k-const", s.number),
        "Color" => ("k-color", s.string),
        "File" => ("file", t.text_2),
        "Folder" => ("folder", t.text_2),
        "Event" => ("k-cmd", t.yellow),
        "Copilot" => ("bot", t.text_2),
        _ => ("k-text", t.text_3),
    }
}

fn detail(it: &Item) -> &str {
    if it.detail.is_empty() && it.kind == "Copilot" {
        "copilot"
    } else {
        &it.detail
    }
}

/// The width fits the rows on show (`top`..) within `cap`: the detail shrinks first, then the
/// label (to an ellipsis).
pub fn menu_box(m: &Menu, top: usize, cw: f32, cap: f32) -> MenuBox {
    let rows = m.items.len().min(MENU_ROWS);
    let shown = || m.items.iter().skip(top).take(rows);
    let chars = |s: &str| s.chars().count();
    let mut label_w = shown()
        .map(|i| chars(&i.label))
        .max()
        .unwrap_or(0)
        .clamp(1, 44);
    let mut detail_w = shown().map(|i| chars(detail(i))).max().unwrap_or(0).min(28);
    let scrolls = m.items.len() > rows;
    let thumb = if scrolls { dc::CMP().thumb } else { 0.0 };
    let fixed = label_x(!m.cmdline) + dc::CMP().end + thumb + 1.0;
    let width = |l: usize, d: usize| {
        let det = if d > 0 {
            dc::CMP().detail_gap + d as f32 * cw
        } else {
            0.0
        };
        fixed + l as f32 * cw + det
    };
    while width(label_w, detail_w) > cap && detail_w > 0 {
        detail_w -= 1;
    }
    while width(label_w, detail_w) > cap && label_w > 4 {
        label_w -= 1;
    }
    let (w, h) = (
        width(label_w, detail_w).ceil(),
        rows as f32 * dc::CMP().row + 2.0,
    );
    MenuBox {
        w,
        h,
        label_w,
        detail_w,
        scrolls,
    }
}

pub(super) fn surface(t: &Theme) -> Div {
    let pal = Pal::of(t);
    div()
        .absolute()
        .bg(pal.card)
        .border_1()
        .border_color(pal.card_edge)
        .shadow(shadows(&[pal.pop_shadow]))
        .overflow_hidden()
}

fn row(it: &Item, on: bool, cmdline: bool, b: MenuBox, cw: f32, t: &Theme) -> Div {
    let pal = Pal::of(t);
    let base = if it.deprecated { t.text_3 } else { t.text_2 };
    let bold = HighlightStyle {
        color: Some(pal.num_cur),
        font_weight: Some(FontWeight::BOLD),
        ..Default::default()
    };
    let hl = match_ranges(&it.label, &it.matched)
        .into_iter()
        .map(|r| (r, bold));
    let text = StyledText::new(SharedString::from(it.label.clone())).with_highlights(hl);
    let (icon, ic) = kind(&it.kind, t);
    let tile = div()
        .size(px(dc::CMP().row))
        .flex_none()
        .mr(px(dc::CMP().gap))
        .bg(ic.opacity(if on { 0.22 } else { 0.15 }))
        .flex()
        .items_center()
        .justify_center()
        .child(
            crate::icons::icon(icon)
                .size(px(dc::CMP().icon))
                .text_color(ic),
        );
    let label = div()
        .w(px(b.label_w as f32 * cw))
        .flex_none()
        .overflow_hidden();
    let label = label
        .text_ellipsis()
        .text_color(base)
        .when(it.deprecated, |d| d.line_through());
    let side = div().ml(px(dc::CMP().detail_gap)).mr(px(dc::CMP().end));
    let side = side
        .w(px(b.detail_w as f32 * cw))
        .flex_none()
        .flex()
        .justify_end();
    let side = side
        .overflow_hidden()
        .text_ellipsis()
        .text_size(px(dc::CMP().docs_code));
    div()
        .flex()
        .items_center()
        .h(px(dc::CMP().row))
        .when(on, |d| d.bg(pal.pop_sel))
        .map(|d| {
            if cmdline {
                d.pl(px(dc::CMP().end))
            } else {
                d.child(tile)
            }
        })
        .child(label.child(text))
        .when(b.detail_w > 0, |d| {
            d.child(side.text_color(t.text_3).child(detail(it).to_owned()))
        })
}

/// The menu list in its box.
pub fn menu(m: &Menu, top: usize, b: MenuBox, cw: f32, t: &Theme) -> Div {
    let n = m.items.len();
    let rows = n.min(MENU_ROWS);
    let right = if b.scrolls { dc::CMP().thumb } else { 0.0 };
    let shown = m.items.iter().enumerate().skip(top).take(rows);
    let list = shown.map(|(i, it)| row(it, m.selected == Some(i), m.cmdline, b, cw, t));
    let list = div()
        .absolute()
        .top_0()
        .left_0()
        .right(px(right))
        .flex()
        .flex_col()
        .children(list);
    let thumb = b.scrolls.then(|| {
        let track = b.h - 2.0;
        let h = (track * rows as f32 / n as f32).max(8.0);
        let at = (track - h) * top as f32 / (n - rows) as f32;
        let bar = div()
            .absolute()
            .right_0()
            .top(px(at))
            .w(px(dc::CMP().thumb))
            .h(px(h));
        bar.bg(Pal::of(t).thumb)
    });
    surface(t)
        .w(px(b.w))
        .h(px(b.h))
        .font_family(fonts::MONO)
        .text_size(px(sz::EDIT_FONT()))
        .line_height(px(dc::CMP().row))
        .whitespace_nowrap()
        .child(list)
        .children(thumb)
}

/// Placed at (x, y) in the page.
pub fn at(el: Div, (x, y): (f32, f32)) -> AnyElement {
    el.left(px(x)).top(px(y)).into_any_element()
}
