//! Find in page: `/` opens the query (each change searches again), Enter keeps the match lit,
//! `n` / `N` step, Esc clears; and the field's Enter and Esc for an address (`O`: a new tab).

use browser_wire::Cmd;
use gpui::{Context, Window};

use super::field::Kind;
use super::view::BrowserView;
use crate::agents::composer::Action;

impl BrowserView {
    /// What the field's key did: go, find, close.
    pub(super) fn field_action(&mut self, action: Action, w: &Window, cx: &mut Context<Self>) {
        let Some(field) = self.field.as_mut() else {
            return;
        };
        match (action, field.kind) {
            (Action::Send, Kind::Address { new }) => {
                let pick = self.addr_pick(cx);
                let typed = self.field.take().map(|mut f| f.draft.take());
                let url =
                    pick.unwrap_or_else(|| browser_wire::normalize_url(&typed.unwrap_or_default()));
                if new && self.host.is_some() && !self.tab.url.is_empty() {
                    self.open_tab(url, true, cx);
                } else {
                    self.go(url, w, cx);
                }
            }
            (Action::Send, Kind::Find) => self.field = None,
            (Action::Leave, Kind::Find) => {
                self.field = None;
                self.query.clear();
                self.tab.found = None;
                self.send(Cmd::FindStop { id: self.tab.id });
            }
            (Action::Leave, _) if !self.tab.url.is_empty() => self.field = None,
            (Action::Changed, Kind::Find) => self.find_typed(),
            (Action::Changed, Kind::Address { .. }) => field.edited(),
            _ => {}
        }
    }

    /// The find field changed: search for what it holds from the top.
    pub(super) fn find_typed(&mut self) {
        let Some(f) = self.field.as_ref().filter(|f| f.kind == Kind::Find) else {
            return;
        };
        self.query = f.draft.text.clone();
        if self.query.is_empty() {
            self.tab.found = None;
            self.send(Cmd::FindStop { id: self.tab.id });
        } else {
            self.find(true, false);
        }
    }

    /// Finds the query: the next match (`next`), or from the start.
    pub(super) fn find(&mut self, forward: bool, next: bool) {
        if self.query.is_empty() {
            return;
        }
        let (id, text) = (self.tab.id, self.query.clone());
        self.send(Cmd::Find {
            id,
            text,
            forward,
            next,
        });
    }
}
