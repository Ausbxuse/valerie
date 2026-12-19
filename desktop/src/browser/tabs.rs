//! The column's tabs (vimium's keys): a new one opens after the active tab, `gt` / `gT` / `[` /
//! `]` / `{n}gt` switch, `x` closes (not the last), `X` reopens; parked pages stay alive, hidden.

use browser_wire::Cmd;
use gpui::Context;

use super::keys::Vim;
use super::view::BrowserView;

impl BrowserView {
    /// `url` in a new tab after the active one; `foreground` switches to it. A background tab
    /// opens at the active page's size, hidden.
    pub(super) fn open_tab(&mut self, url: String, foreground: bool, cx: &mut Context<Self>) {
        if self.host.is_none() {
            return;
        }
        let page = self.attach(url.clone(), cx);
        if !foreground && let Some((w, h, scale)) = self.tab.sent.get() {
            let id = page.id;
            self.send(Cmd::Open {
                id,
                url,
                w,
                h,
                scale,
            });
            self.send(Cmd::Hidden { id, hidden: true });
            page.sent.set(Some((w, h, scale)));
        }
        let old = self.tab.id;
        if self.ring.open(&mut self.tab, page, foreground) {
            self.switched(old);
        }
        cx.notify();
    }

    /// The active tab changed from `old`: that page hides, the new one shows (or opens at the
    /// next paint, the first time).
    fn switched(&mut self, old: browser_wire::Id) {
        self.send(Cmd::Hidden {
            id: old,
            hidden: true,
        });
        if self.tab.sent.get().is_some() {
            let id = self.tab.id;
            self.send(Cmd::Hidden { id, hidden: false });
        }
        self.end_hints();
        self.vim.reset();
        self.activated();
    }

    /// Every tab's title and address, in tab order (the picker's `%` rows).
    pub fn tab_list(&self) -> Vec<(String, String)> {
        let tabs = self.ring.ordered(&self.tab).into_iter();
        tabs.map(|p| (p.title.clone(), p.url.clone())).collect()
    }

    /// Tab `n` (0-based) becomes the active one (a picked `%` row).
    pub fn show_tab(&mut self, n: usize, cx: &mut Context<Self>) {
        let old = self.tab.id;
        if self.ring.goto(&mut self.tab, n) {
            self.switched(old);
        }
        cx.notify();
    }

    pub(super) fn tab_key(&mut self, v: Vim, cx: &mut Context<Self>) {
        let old = self.tab.id;
        let moved = match v {
            Vim::TabNext => self.ring.step(&mut self.tab, 1),
            Vim::TabPrev => self.ring.step(&mut self.tab, -1),
            Vim::TabGo(n) => self.ring.goto(&mut self.tab, n - 1),
            Vim::TabClose => return self.close_tab(),
            Vim::TabReopen => return self.reopen_tab(cx),
            _ => false,
        };
        if moved {
            self.switched(old);
        }
    }

    /// `x`: the tab goes (its address kept for `X`); the next one takes over. The only tab
    /// stays.
    fn close_tab(&mut self) {
        let Some(gone) = self.ring.close(&mut self.tab) else {
            return;
        };
        if let Some(host) = &self.host {
            host.close(gone.id);
        }
        self.closed.push(gone.url);
        self.switched(gone.id);
    }

    fn reopen_tab(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.closed.pop() {
            self.open_tab(url, true, cx);
        }
    }
}
