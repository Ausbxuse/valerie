//! The picker's past-session I/O: the selected session's preview fetched once from its host,
//! and the `!` words searched on the server as they are typed; both on a background thread, the
//! answers handed to the sheet.

use std::collections::HashMap;

use gpui::{AppContext, Context, Div};
use valerie_proto::past::Past;

use super::chat::Chat;
use super::chat_view::column;
use super::find::{Asks, words};
use super::item::{Go, Item};
use super::past;
use super::view::PickerView;
use crate::theme::Theme;

/// The previews fetched or on their way (`None`), by host and session; the search's asks.
#[derive(Default)]
pub struct Side {
    chats: HashMap<(String, String), Option<Chat>>,
    asks: Asks,
}

fn session(it: Option<&Item>) -> Option<&Past> {
    match &it?.go {
        Go::Resume(p) | Go::Read(p) => Some(p),
        _ => None,
    }
}

impl PickerView {
    /// The query or the selection may have moved: search the new words, preview the new row.
    pub(super) fn follow_past(&mut self, cx: &mut Context<Self>) {
        if let Some(w) = self.side.asks.typed(words(&self.state.query)) {
            self.search(w, cx);
        }
        let Some(p) = session(self.state.selected()).cloned() else {
            return;
        };
        let key = (p.host.clone(), p.session.clone());
        if self.side.chats.contains_key(&key) {
            return;
        }
        self.side.chats.insert(key.clone(), None);
        let job = cx.background_spawn(async move { past::preview(&p).map(|v| Chat::new(&p, &v)) });
        cx.spawn(async move |this, cx| {
            let chat = job.await.unwrap_or_default();
            let _ = this.update(cx, |v, cx| {
                v.side.chats.insert(key, Some(chat));
                cx.notify();
            });
        })
        .detach();
    }

    fn search(&mut self, words: String, cx: &mut Context<Self>) {
        let w = words.clone();
        let job = cx.background_spawn(async move { past::find(&w) });
        cx.spawn(async move |this, cx| {
            let rows = job.await.unwrap_or_default();
            let _ = this.update(cx, |v, cx| {
                v.state.found(words, rows);
                if let Some(next) = v.side.asks.answered() {
                    v.search(next, cx);
                }
                v.follow_past(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The selected past session's preview column, when a past session is selected.
    pub(super) fn preview(&self, t: &Theme) -> Option<Div> {
        let it = self.state.selected()?;
        let p = session(Some(it))?;
        let chat = self.side.chats.get(&(p.host.clone(), p.session.clone()));
        Some(column(p, &it.trail, chat.and_then(Option::as_ref), t))
    }
}
