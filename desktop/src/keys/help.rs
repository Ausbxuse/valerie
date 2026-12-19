//! The keys panel (F1, iter-864's keyhelp): a column at the window's right, beside the columns,
//! with the tabs "This view" (the focused view's own keys, following the focus), "Everywhere"
//! (this run's window chords) and "Terminal" (the prefix's keys), and a search over all three.
//! Enter runs the selected window action; Esc (the search cleared first) or F1 closes it, the keys back to the column.

use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, ScrollHandle, Window, div,
    prelude::*, px,
};

use super::bind;
use super::rows::{self, Section, Tab};
use super::views::View;
use crate::fonts::SANS;
use crate::shell::keymap::Action;
use crate::theme::{Theme, size as sz};

pub enum KeysHelpEvent {
    /// The panel closes; the keys go back to the focused column.
    Close,
    /// Run this window action (the panel stays).
    Run(Action),
}

pub struct KeysHelp {
    pub(super) focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    pub(super) view: Option<View>,
    pub(super) tab: Tab,
    pub(super) query: String,
    /// The selected row across the shown sections.
    pub(super) sel: usize,
    /// A key moved the selection: scroll it into view on the next frame.
    pub(super) reveal: bool,
    everywhere: Vec<Section>,
}

impl EventEmitter<KeysHelpEvent> for KeysHelp {}

impl KeysHelp {
    /// The panel for `view`, with the keyboard.
    pub fn new(view: Option<View>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        KeysHelp {
            focus,
            scroll: ScrollHandle::new(),
            view,
            tab: Tab::View,
            query: String::new(),
            sel: 0,
            reveal: false,
            everywhere: rows::everywhere(&bind::current()),
        }
    }

    pub fn view(&self) -> Option<View> {
        self.view
    }

    /// The focus moved to a column of `view`: "This view" shows its keys.
    pub fn set_view(&mut self, view: Option<View>, cx: &mut Context<Self>) {
        if view != self.view {
            self.view = view;
            if self.tab == Tab::View {
                self.sel = 0;
            }
            cx.notify();
        }
    }

    /// The rows on screen: the tab's, or every tab's matches while searching.
    pub(super) fn shown(&self) -> Vec<Section> {
        if !self.query.trim().is_empty() {
            return rows::search(self.view, &self.everywhere, &self.query);
        }
        rows::of_tab(self.tab, self.view, &self.everywhere)
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let m = ks.modifiers;
        if m.alt || m.platform {
            return;
        }
        let n = rows::count(&self.shown());
        match (m.control, ks.key.as_str()) {
            (false, "escape") | (true, "[" | "c") if !self.query.is_empty() => self.typed(None),
            (false, "escape") | (true, "[" | "c") => cx.emit(KeysHelpEvent::Close),
            (false, "tab") => {
                let tab = self.tab.step(if m.shift { -1 } else { 1 });
                self.open_tab(tab);
            }
            (false, "down") | (true, "n" | "j") => self.sel = (self.sel + 1).min(n.max(1) - 1),
            (false, "up") | (true, "p" | "k") => self.sel = self.sel.saturating_sub(1),
            (false, "enter") => {
                let shown = self.shown();
                if let Some(a) = rows::nth(&shown, self.sel).and_then(|r| r.action) {
                    cx.emit(KeysHelpEvent::Run(a));
                }
            }
            (false, "backspace") | (true, "h") => {
                self.query.pop();
                self.sel = 0;
            }
            (true, "u") => self.typed(None),
            (false, _) => match ks.key_char.as_deref() {
                Some(t) if !t.is_empty() && !t.chars().any(char::is_control) => self.typed(Some(t)),
                _ => return,
            },
            _ => return,
        }
        self.reveal = true;
        cx.stop_propagation();
        cx.notify();
    }

    pub(super) fn open_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.reveal = true;
        self.typed(None);
    }

    /// Adds `text` to the search (None: clears it); the first row is selected.
    fn typed(&mut self, text: Option<&str>) {
        match text {
            Some(t) => self.query.push_str(t),
            None => self.query.clear(),
        }
        self.sel = 0;
    }

    /// Selects row `i` (a click).
    pub(super) fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.sel = i;
        cx.notify();
    }
}

impl Focusable for KeysHelp {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for KeysHelp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::current(window);
        let shown = self.shown();
        self.sel = self.sel.min(rows::count(&shown).max(1) - 1);
        let focused = self.focus.is_focused(window);
        div()
            .id("keys-help")
            .key_context("KeysHelp")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .w(px(sz::KEYS_W()))
            .flex_none()
            .mt(px(sz::SHEET_MARGIN()))
            .flex()
            .flex_col()
            .bg(t.bg)
            .border_l_1()
            .border_color(t.line)
            .font_family(SANS)
            .text_size(px(sz::KEYS_FONT().0))
            .line_height(px(sz::KEYS_FONT().1))
            .text_color(t.text)
            .child(self.header(&t))
            .child(self.search_box(focused, &t))
            .child(self.tabs(&t, cx))
            .child(self.list(&shown, &t, cx))
            .child(self.footer(&t))
    }
}
