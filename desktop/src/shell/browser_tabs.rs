//! The shell's side of its browser and viewer columns: the browser tabs as the picker's `%` rows
//! (iter-864's tabs scope) and a picked one shown, `ga`'s card on the window's agent's composer,
//! and a PDF's outline as the picker's symbols (`t`) and a picked entry's jump.

use gpui::{App, Context, Entity, Subscription, Window};

use super::super::view::Shell;
use crate::browser::events::ToAgent;
use crate::browser::view::BrowserView;
use crate::picker::item::{Go, Item, Kind};
use crate::picker::mode::Mode;
use crate::viewers::view::{OutlineAsked, ViewerView};

impl Shell {
    /// The window's browser columns' tabs, as the picker's `%` rows.
    pub(in crate::shell) fn browser_tabs(&self, cx: &App) -> Vec<crate::picker::item::Item> {
        let ids: Vec<_> = self.strip.ids().collect();
        let browsers = self.sheets.iter().filter(|s| ids.contains(&s.id));
        let tabs = browsers.filter_map(|s| {
            let b = s.sheet.view().downcast::<BrowserView>().ok()?;
            Some((s.id, b.read(cx).tab_list()))
        });
        let rows = tabs.flat_map(|(id, list)| {
            let each = list.into_iter().enumerate();
            each.map(move |(n, t)| crate::picker::item::Item::tab(id, n, t))
        });
        rows.collect()
    }

    /// Browser column `id` shows its tab `n`.
    pub(in crate::shell) fn show_tab(
        &self,
        id: super::super::strip::ColId,
        n: usize,
        cx: &mut App,
    ) {
        let slot = self.sheets.iter().find(|s| s.id == id);
        if let Some(b) = slot.and_then(|s| s.sheet.view().downcast::<BrowserView>().ok()) {
            b.update(cx, |b, cx| b.show_tab(n, cx));
        }
    }

    /// What a browser column asks of the shell: `ga`'s card.
    pub(in crate::shell) fn browser_subs(
        &self,
        browser: &Entity<BrowserView>,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let ga = self.agent_card(browser, cx);
        vec![ga]
    }

    /// `ga`'s card from a browser or viewer column on the window's agent's composer; the keyboard
    /// stays where it is, as iter-864's `add_context` and the editor's `ga`.
    pub(in crate::shell) fn agent_card<V: gpui::EventEmitter<ToAgent>>(
        &self,
        view: &Entity<V>,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe(view, |this, _, ask: &ToAgent, cx| {
            let composer = this.agents.read(cx).composer.clone();
            let (at, text) = (ask.at.clone(), ask.text.clone());
            composer.update(cx, |c, cx| c.quote(at.clone(), text, cx));
            this.sent_note(&at, cx);
        })
    }

    /// What a viewer column asks of the shell: `ga`'s card, and `t`'s outline picker.
    pub(in crate::shell) fn viewer_subs(
        &self,
        viewer: &Entity<ViewerView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let toc = cx.subscribe_in(viewer, window, |this, _, _: &OutlineAsked, window, cx| {
            this.open_picker(Mode::Scope(Kind::Symbol), window, cx);
        });
        let source = cx.subscribe_in(
            viewer,
            window,
            |this, from, pos: &crate::viewers::view::SourcePosition, window, cx| {
                let Some((_, _, path)) = this.viewer.as_ref().filter(|(_, v, _)| v == from) else {
                    return;
                };
                let path = path.clone();
                if let Some((id, ed)) = this.shown_editor(cx) {
                    if crate::shell::files::shown_file(ed.read(cx)).as_deref() != Some(&path) {
                        ed.read(cx)
                            .open_file(std::path::Path::new(&path), Some(pos.0));
                    }
                    ed.read(cx).pick_line(pos.0, pos.1);
                    this.strip.focus(id);
                    this.settle(window, cx);
                }
            },
        );
        vec![self.agent_card(viewer, cx), toc, source]
    }

    /// The focused column's PDF outline as symbol rows, when the focused column is a viewer.
    pub(in crate::shell) fn outline_rows(&self, cx: &App) -> Option<Vec<Item>> {
        let id = self.strip.focused();
        let slot = self.sheets.iter().find(|s| s.id == id)?;
        let viewer = slot.sheet.view().downcast::<ViewerView>().ok()?;
        let rows = viewer.read(cx).outline(cx).into_iter().enumerate();
        let row = |(i, (title, depth)): (usize, (String, u32))| {
            let label = format!("{}{title}", "  ".repeat(depth as usize));
            Item::new(Kind::Symbol, label, String::new(), Go::Outline(id, i))
        };
        Some(rows.map(row).collect())
    }

    /// A picked outline entry: its viewer focused, at the entry.
    pub(in crate::shell) fn outline_go(
        &mut self,
        id: super::super::strip::ColId,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let slot = self.sheets.iter().find(|s| s.id == id);
        if let Some(v) = slot.and_then(|s| s.sheet.view().downcast::<ViewerView>().ok()) {
            v.update(cx, |v, cx| v.outline_jump(i, cx));
        }
        self.strip.focus(id);
        self.settle(window, cx);
    }
}
