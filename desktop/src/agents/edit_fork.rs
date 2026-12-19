//! Edit an earlier prompt (`e`): its words go into the composer under an "Editing" bar; Enter
//! sends them in its place (the server's rewind, `routes::edit`), Esc cancels. Claude only.

use gpui::{AnyElement, Context, Window, div, prelude::*, px};
use valerie_proto::{Edit, routes};

use super::composer_view::ComposerView;
use super::steps::{Body, Row};
use super::view::AgentsView;
use crate::client;
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::{CAPTION, COMPOSER_PAD, TRAY_ICON};

/// The prompt being edited, as Claude's rewind list finds it.
#[derive(Clone, Debug, PartialEq)]
pub struct Editing {
    pub was: String,
    /// How many later prompts say the same words (the list is climbed from the last).
    pub nth: usize,
}

/// The prompt `e` edits: the hovered bubble, else the last sent one.
pub fn pick(rows: &[Row], hovered: Option<&str>) -> Option<Editing> {
    let prompts: Vec<(&str, &str)> = rows
        .iter()
        .filter_map(|r| match &r.body {
            Body::User(text) if !text.trim().is_empty() => Some((r.key.as_str(), text.as_str())),
            _ => None,
        })
        .collect();
    let at = hovered
        .and_then(|h| prompts.iter().position(|(k, _)| *k == h))
        .or(prompts.len().checked_sub(1))?;
    let was = prompts[at].1.trim().to_owned();
    let nth = prompts[at + 1..]
        .iter()
        .filter(|(_, t)| t.trim() == was)
        .count();
    Some(Editing { was, nth })
}

/// The bar over the composer while it edits: a pencil, then what Enter and Esc do, or why the
/// last try was refused (nothing changed in the agent then).
pub fn bar(t: &Theme, refused: Option<&str>) -> AnyElement {
    let hint = match refused {
        Some(why) => div().text_color(t.red).child(format!("· {why}")),
        None => div().child("· Enter sends in its place · Esc cancels"),
    };
    div()
        .flex()
        .items_center()
        .gap(px(COMPOSER_PAD() / 2.0))
        .px(px(COMPOSER_PAD() * 2.0))
        .pb(px(COMPOSER_PAD()))
        .text_size(px(CAPTION().0))
        .line_height(px(CAPTION().1))
        .text_color(t.text_3)
        .child(icon("pencil").size(px(TRAY_ICON())).text_color(t.text_2))
        .child(div().text_color(t.text_2).child("Editing"))
        .child(hint)
        .into_any_element()
}

impl ComposerView {
    /// Opens (with its words in the box) or closes the edit of an earlier prompt.
    pub fn set_editing(
        &mut self,
        editing: Option<super::edit_fork::Editing>,
        cx: &mut Context<Self>,
    ) {
        self.composer.take();
        self.refused = None;
        if let Some(e) = &editing {
            self.composer.restore(e.was.clone());
        }
        self.editing = editing;
        cx.notify();
    }
}

impl AgentsView {
    /// `e`: the hovered prompt's words into the composer, in edit mode, with the keyboard.
    pub(super) fn start_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hovered = self.hovered.clone();
        self.start_edit_at(hovered.as_deref(), window, cx);
    }

    /// The pencil or `e`: prompt `key` (else the last) into the composer, in edit mode.
    pub(super) fn start_edit_at(
        &mut self,
        key: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Preview prompts can be shortened or indexed from a cached suffix.
        let claude = !self.state.awaiting && self.state.agent().is_some();
        let Some(editing) = pick(&self.rows, key).filter(|_| claude) else {
            return;
        };
        self.composer
            .update(cx, |c, cx| c.set_editing(Some(editing), cx));
        window.focus(&self.composer.read(cx).focus_handle(), cx);
    }

    /// Sends `text` in place of the edited prompt; a refusal puts it back in the composer.
    pub(super) fn send_edit(&mut self, editing: Editing, text: String, cx: &mut Context<Self>) {
        let Some(id) = self.state.open.clone() else {
            return;
        };
        let body = Edit {
            was: editing.was.clone(),
            nth: editing.nth,
            text: text.clone(),
        };
        let path = id.route(&routes::edit(id.pid));
        let body = serde_json::to_value(body).unwrap_or_default();
        cx.spawn(async move |this, cx| {
            let sent = cx
                .background_spawn(async move { client::post(&path, body) })
                .await;
            if let Err(why) = sent {
                eprintln!("valerie: edit: {why}");
                let _ = this.update(cx, |this, cx| {
                    this.composer.update(cx, |c, cx| {
                        c.set_editing(Some(editing), cx);
                        c.composer.take();
                        c.composer.restore(text);
                        c.refused = Some(why.to_string());
                    })
                });
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(texts: &[(&str, &str)]) -> Vec<Row> {
        let row = |(k, t): &(&str, &str)| Row {
            key: k.to_string(),
            body: match k.starts_with('u') {
                true => Body::User(t.to_string()),
                false => Body::Reply(t.to_string()),
            },
        };
        texts.iter().map(row).collect()
    }

    #[test]
    fn the_hovered_bubble_or_else_the_last_is_edited() {
        let rs = rows(&[
            ("u1", "run the tests"),
            ("r1", "ok"),
            ("u2", "run the tests"),
            ("u3", "ship it"),
        ]);
        let at = |h: Option<&str>| pick(&rs, h).map(|e| (e.was, e.nth));
        assert_eq!(at(None), Some(("ship it".into(), 0)));
        assert_eq!(at(Some("u1")), Some(("run the tests".into(), 1)));
        assert_eq!(at(Some("u2")), Some(("run the tests".into(), 0)));
        assert_eq!(at(Some("r1")), Some(("ship it".into(), 0)));
        assert_eq!(pick(&rows(&[("r1", "hi")]), None), None);
    }
}
