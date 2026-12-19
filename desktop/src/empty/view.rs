//! The empty window drawn as iter-864's: "recent" over up to nine rows (number, file icon, name,
//! its folder dim), the chosen row on the picker's pill, "nothing opened yet" without rows;
//! centred a little above the middle of the stage.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{App, ClickEvent, Div, Window, div, prelude::*, px};

use crate::fonts;
use crate::icons::icon;
use crate::picker::item::tilde;
use crate::theme::{Theme, size};

/// What a click on row `i` runs.
pub type OnOpen = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// The list over the whole stage: `rows` (at most `keys::MAX_ROWS`), row `sel` chosen.
pub fn list(rows: &[PathBuf], sel: usize, t: &Theme, open: OnOpen) -> Div {
    let caption = div()
        .px(px(size::PICK_ROW_X()))
        .pb(px(size::PICK_PAD()))
        .font_family(fonts::SANS)
        .text_size(px(size::CAPTION().0))
        .text_color(t.text_3)
        .child("recent");
    let body = div()
        .w(px(size::EMPTY_W()))
        .flex()
        .flex_col()
        .font_family(fonts::MONO)
        .text_size(px(size::PICK_FONT()))
        .child(caption);
    let body = match rows.is_empty() {
        true => body.child(
            div()
                .px(px(size::PICK_ROW_X()))
                .text_color(t.text_3)
                .child("nothing opened yet"),
        ),
        false => body.children(
            rows.iter()
                .enumerate()
                .map(|(i, p)| row(i, p, i == sel, t, open.clone())),
        ),
    };
    crate::newtask::draw::layer()
        .pb(px(size::EMPTY_LIFT()))
        .child(body)
}

fn row(i: usize, path: &Path, on: bool, t: &Theme, open: OnOpen) -> gpui::Stateful<Div> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let dir = path.parent().map(|d| tilde(&d.to_string_lossy()));
    let hover = t.pick_sel;
    div()
        .id(("empty-row", i))
        .h(px(size::PICK_ROW()))
        .flex()
        .items_center()
        .gap(px(size::PICK_PAD()))
        .px(px(size::PICK_ROW_X()))
        .rounded(px(size::PICK_CHIP_RADIUS()))
        .whitespace_nowrap()
        .overflow_hidden()
        .cursor_pointer()
        .when(on, |d| d.bg(t.pick_sel))
        .when(!on, |d| d.hover(move |s| s.bg(hover.opacity(0.5))))
        .on_click(move |_: &ClickEvent, w, cx| open(i, w, cx))
        .child(
            div()
                .flex_none()
                .text_color(t.text_3)
                .child(format!("{}", i + 1)),
        )
        .child(icon("file").size(px(size::PICK_ICON())).text_color(if on {
            t.text_2
        } else {
            t.text_3
        }))
        .child(
            div()
                .flex_none()
                .text_color(if on { t.text } else { t.text_2 })
                .child(name.unwrap_or_default()),
        )
        .child(
            div()
                .flex_shrink()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .text_color(t.text_3)
                .child(dir.unwrap_or_default()),
        )
}
