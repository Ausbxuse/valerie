//! The keys panel (F1) beside the columns: opening and closing it, following the focused
//! column's kind while open, and its events (the keys back to the column, run an action).

use gpui::{AnyElement, AnyView, App, Context, Entity, Subscription, Window, prelude::*};

use super::view::Shell;
use crate::agents::view::AgentsView;
use crate::browser::view::BrowserView;
use crate::editor::view::EditorView;
use crate::files::view::FilesView;
use crate::keys::help::{KeysHelp, KeysHelpEvent};
use crate::keys::views::View;
use crate::shim::host::TermHost;
use crate::term::view::TermView;
use crate::todo::view::TodoView;
use crate::viewers::view::ViewerView;

/// The open panel and its events' subscription.
pub struct Panel {
    view: Entity<KeysHelp>,
    _sub: Subscription,
}

impl Shell {
    /// F1: opens the panel with the keyboard, or closes it.
    pub(super) fn toggle_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.keys.take().is_some() {
            return self.settle(window, cx);
        }
        let shown = self.focused_view(cx);
        let view = cx.new(|cx| KeysHelp::new(shown, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, ev: &KeysHelpEvent, window, cx| {
            if let KeysHelpEvent::Close = ev {
                this.keys = None;
            }
            this.settle(window, cx);
            if let KeysHelpEvent::Run(action) = ev {
                this.run(*action, window, cx);
            }
        });
        self.keys = Some(Panel { view, _sub: sub });
        cx.notify();
    }

    /// Each frame: the panel shows the focused column's keys; its element, while open.
    pub(super) fn keys_follow(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.focused_view(cx);
        let view = &self.keys.as_ref()?.view;
        if view.read(cx).view() != shown {
            view.update(cx, |k, cx| k.set_view(shown, cx));
        }
        Some(view.clone().into_any_element())
    }

    fn focused_view(&self, cx: &App) -> Option<View> {
        if self.strip.ids().next().is_none() {
            return Some(View::Empty);
        }
        let focused = self.strip.focused();
        if self.editor_over(focused, cx).is_some() {
            return Some(View::Editor);
        }
        let slot = self.sheets.iter().find(|s| s.id == focused);
        slot.and_then(|s| key_view(&s.sheet.view()))
    }
}

/// Which view's keys the keys panel lists for the column `v`.
fn key_view(v: &AnyView) -> Option<View> {
    fn is<T: Render>(v: &AnyView) -> bool {
        v.clone().downcast::<T>().is_ok()
    }
    let kinds = [
        (
            is::<AgentsView>(v) || is::<crate::agentterm::AgentColumn>(v),
            View::Agent,
        ),
        (is::<TermView>(v) || is::<TermHost>(v), View::Terminal),
        (is::<TodoView>(v), View::Todo),
        (is::<FilesView>(v), View::Files),
        (is::<BrowserView>(v), View::Browser),
        (is::<EditorView>(v), View::Editor),
        (is::<ViewerView>(v), View::Viewer),
        (is::<crate::review::view::ReviewView>(v), View::Review),
    ];
    kinds.into_iter().find(|(on, _)| *on).map(|(_, view)| view)
}
