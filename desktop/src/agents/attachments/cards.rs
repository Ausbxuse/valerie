//! The composer's attachment cards above the text, and what puts them there: Ctrl-v of a
//! picture, copied files or a long paste, and files dropped on the box.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyElement, ClipboardEntry, Context, ExternalPaths, FontWeight, Image, MouseButton, ObjectFit,
    SharedString, div, img, prelude::*, px,
};

use super::model::{Item, Paste, is_image, line_count, paste};
use super::remote::format;
use crate::agents::composer::Key;
use crate::agents::composer_view::ComposerView;
use crate::fonts::SANS;
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::cp;

#[allow(non_snake_case)]
fn CARD() -> f32 {
    cp(60.0)
}

impl ComposerView {
    /// Ctrl-v: pictures and copied files become cards, a long paste one card; the text that's
    /// left (if any) is for the box to type.
    pub(crate) fn paste_attachments(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let item = cx.read_from_clipboard()?;
        let mut typed = None;
        for entry in item.entries() {
            match entry {
                ClipboardEntry::Image(im) => self.add_picture(im.bytes.clone()),
                ClipboardEntry::ExternalPaths(ps) => self.add_paths(ps.paths().to_vec()),
                ClipboardEntry::String(s) => match paste(s.text()) {
                    Paste::Files(ps) => self.add_paths(ps),
                    Paste::Big => self
                        .attached
                        .add(Item::Pasted(s.text().replace("\r\n", "\n"))),
                    Paste::Type => typed = Some(s.text().to_owned()),
                },
            }
        }
        cx.notify();
        typed
    }

    /// Files (pasted or dropped): a picture as its bytes, anything else as its path.
    pub(crate) fn add_paths(&mut self, paths: Vec<PathBuf>) {
        for path in paths {
            let bytes = is_image(&path).then(|| std::fs::read(&path).ok()).flatten();
            match bytes.filter(|b| format(b).is_some()) {
                Some(b) => self.add_picture(b),
                None => self.attached.add(Item::File(path)),
            }
        }
    }

    /// Lines sent from the editor (`ga`): a card named `path:first-last`.
    pub fn quote(&mut self, at: String, text: String, cx: &mut Context<Self>) {
        self.attached.add(Item::Quote(at, text));
        cx.notify();
    }

    fn add_picture(&mut self, bytes: Vec<u8>) {
        if format(&bytes).is_some() {
            self.attached.add(Item::Image(Arc::new(bytes)));
        }
    }

    /// Backspace with the caret at the start removes the last card.
    pub(crate) fn backspace_card(&mut self, key: &Key) -> bool {
        matches!(key, Key::Backspace) && self.attached.backspace(self.composer.cursor)
    }

    /// The box takes dropped files as cards.
    pub(crate) fn on_drop_files(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        self.add_paths(paths.paths().to_vec());
        cx.notify();
    }

    /// The cards above the text, each with its × on the corner.
    pub(crate) fn cards_el(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.attached.is_empty() {
            return None;
        }
        let cards = self.attached.items.iter().enumerate().map(|(i, item)| {
            let body = match item {
                Item::Image(bytes) => picture(bytes, t),
                Item::File(path) => {
                    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                    let dir = path.parent().map(|d| d.display().to_string());
                    file_card(name.unwrap_or_default(), dir.unwrap_or_default(), t)
                }
                Item::Pasted(text) => file_card(
                    "Pasted text".into(),
                    format!("{} lines", line_count(text)),
                    t,
                ),
                Item::Quote(at, text) => {
                    let name = at.rsplit('/').next().unwrap_or(at).to_owned();
                    file_card(name, format!("{} lines", line_count(text)), t)
                }
            };
            div()
                .id(SharedString::from(format!("attachment-{i}")))
                .relative()
                .flex_none()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |v, _, _, cx| v.toggle_preview(i, cx)))
                .child(body)
                .child(x_button(i, t, cx))
        });
        let cards: Vec<_> = cards.collect();
        let row = div()
            .relative()
            .flex()
            .flex_wrap()
            .gap(px(cp(8.0)))
            .pb(px(cp(10.0)));
        let preview = self.preview_el(t, cx);
        Some(row.children(cards).children(preview).into_any_element())
    }
}

fn picture(bytes: &Arc<Vec<u8>>, t: &Theme) -> AnyElement {
    let fmt = format(bytes).unwrap_or(gpui::ImageFormat::Png);
    let image = Arc::new(Image::from_bytes(fmt, bytes.as_ref().clone()));
    div()
        .size(px(CARD()))
        .rounded(px(cp(10.0)))
        .border_1()
        .border_color(t.line)
        .bg(t.bg_2)
        .flex()
        .items_center()
        .justify_center()
        .child(
            img(image)
                .size(px(CARD() - 2.0))
                .object_fit(ObjectFit::Contain)
                .rounded(px(cp(9.0))),
        )
        .into_any_element()
}

fn file_card(name: String, sub: String, t: &Theme) -> AnyElement {
    let tile = div()
        .flex_none()
        .size(px(cp(42.0)))
        .rounded(px(cp(8.0)))
        .bg(t.accent)
        .flex()
        .items_center()
        .justify_center()
        .child(icon("file").size(px(cp(20.0))).text_color(t.bg));
    let words = div()
        .flex()
        .flex_col()
        .font_family(SANS)
        .whitespace_nowrap()
        .child(
            div()
                .text_size(px(cp(14.0)))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text)
                .child(clip(&name, 40)),
        )
        .child(
            div()
                .text_size(px(cp(12.5)))
                .text_color(t.text_3)
                .child(clip(&sub, 48)),
        );
    div()
        .h(px(CARD()))
        .flex()
        .items_center()
        .gap(px(cp(10.0)))
        .pl(px(cp(8.0)))
        .pr(px(cp(14.0)))
        .rounded(px(cp(10.0)))
        .border_1()
        .border_color(t.line)
        .bg(t.bg)
        .child(tile)
        .child(words)
        .into_any_element()
}

fn x_button(i: usize, t: &Theme, cx: &mut Context<ComposerView>) -> AnyElement {
    div()
        .id(SharedString::from(format!("attachment-x-{i}")))
        .absolute()
        .top(px(-cp(7.0)))
        .right(px(-cp(7.0)))
        .size(px(cp(20.0)))
        .rounded_full()
        .bg(t.text)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(icon("x").size(px(cp(11.0))).text_color(t.bg))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(cx.listener(move |v, _, _, cx| {
            v.attached.remove(i);
            cx.notify();
        }))
        .into_any_element()
}

/// `text` cut to `n` characters with an ellipsis.
fn clip(text: &str, n: usize) -> String {
    match text.char_indices().nth(n) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}
