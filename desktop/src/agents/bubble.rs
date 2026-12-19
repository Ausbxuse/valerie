//! The user's bubble: right, at most 70 % of the column, shrunk to fit; under a sent one a
//! copy button (and for Claude a pencil that edits it) that shows on hover; under a queued or
//! failed one a small note in the same room (one on its way looks sent, as iter-864's sendfinal).

use gpui::{AnyElement, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};
use gpui::{InteractiveElement, relative};

use super::attachments::sent::pictures;
use super::attachments::{sent_chips, sent_context};
use super::copy;
use super::prose_text::{At, Laid, Sel, marked, styled};
use super::rows::Ctx;
use super::rows::OnKey;
use crate::fonts::SANS;
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::{
    BUBBLE_FONT, BUBBLE_LINE, BUBBLE_PAD_X, BUBBLE_PAD_Y, BUBBLE_RADIUS, BUBBLE_SHARE, CAPTION,
    COPY_BUTTON, COPY_ICON, COPY_ROW, cp,
};

/// What shows under a bubble instead of its copy button.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    Queued,
    Failed(String),
}

impl Note {
    pub fn words(&self) -> String {
        match self {
            Note::Queued => "queued".into(),
            Note::Failed(why) => format!("not sent: {why}"),
        }
    }
}

/// The bubble of row `key`; `note` for one the transcript doesn't hold yet; its words are one
/// unit of the mouse selection (`sel`).
pub fn bubble(key: &str, text: &str, note: Option<&Note>, cx: &Ctx, sel: &Sel) -> AnyElement {
    let theme = cx.theme;
    let (text, paths) = valerie_proto::images::attached_images(text);
    let (words, context) = sent_context::split(&text);
    let chips = (!context.is_empty()).then(|| sent_chips::chips(key, &context, cx));
    let text = words.as_str();
    let shown = cx.agent.filter(|_| !paths.is_empty());
    let pictures = shown.map(|id| pictures(id, &paths, key, cx.scale, &cx.on_picture, theme));
    let group = SharedString::from(format!("user-{key}"));
    let words = div()
        .max_w(relative(BUBBLE_SHARE))
        .px(px(BUBBLE_PAD_X()))
        .py(px(BUBBLE_PAD_Y()))
        .rounded(px(BUBBLE_RADIUS()))
        .bg(theme.bubble)
        .text_color(theme.bubble_fg)
        .font_family(SANS)
        .text_size(px(BUBBLE_FONT()))
        .line_height(px(BUBBLE_LINE()))
        .child(selectable(text, sel, &theme.on_bubble()));
    let under = match note {
        None => copy_row(key, text, &group, cx, theme),
        // the copy row's room: a bubble queued, then taken, keeps its height
        Some(note) => div()
            .h(px(COPY_ROW()))
            .pt(px(cp(4.0)))
            .font_family(SANS)
            .text_size(px(CAPTION().0))
            .line_height(px(CAPTION().1))
            .text_color(match note {
                Note::Failed(_) => theme.red,
                _ => theme.text_3,
            })
            .child(note.words())
            .into_any_element(),
    };
    div()
        .id(group.clone())
        .group(group)
        .w_full()
        .flex()
        .flex_col()
        .items_end()
        .children(pictures)
        .children(chips)
        .child(words)
        .child(under)
        .into_any_element()
}

/// The copy button under a sent bubble, hidden until the pointer is over the bubble (and
/// while it shows its check).
fn copy_row(key: &str, text: &str, group: &SharedString, cx: &Ctx, t: &Theme) -> AnyElement {
    let id = format!("copy-user-{key}");
    let button = copy::button(id, text.trim_end().to_string(), COPY_BUTTON(), cx.copied, t);
    let shown = cx.copied.shows(&format!("copy-user-{key}"));
    let pencil = cx.on_edit.clone().map(|on_edit| pencil(key, on_edit, t));
    div()
        .mt(px(COPY_ROW() - COPY_BUTTON()))
        .mr(px(-cp(6.0)))
        .h(px(COPY_BUTTON()))
        .flex()
        .items_center()
        .when(!shown, |d| {
            d.opacity(0.0)
                .group_hover(group.clone(), |s| s.opacity(1.0))
        })
        .children(pencil)
        .child(button)
        .into_any_element()
}

/// The pencil beside the copy button: edits this prompt, as `e` does.
fn pencil(key: &str, on_edit: OnKey, t: &Theme) -> AnyElement {
    let (key, hover) = (key.to_owned(), t.hover);
    div()
        .id(SharedString::from(format!("edit-user-{key}")))
        .flex_none()
        .size(px(COPY_BUTTON()))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(icon("pencil").size(px(COPY_ICON())).text_color(t.text_2))
        .on_click(move |_, window, cx| on_edit(&key, window, cx))
        .into_any_element()
}

/// The bubble's words, the whole of their unit.
fn selectable(text: &str, sel: &Sel, theme: &Theme) -> AnyElement {
    let at = Some(At {
        sel,
        unit: 0,
        base: 0,
        total: text.len(),
    });
    let words = styled(text.to_owned(), Vec::new(), at, theme);
    let layout = Laid::Text(words.layout().clone());
    marked(words.into_any_element(), layout, at)
}
