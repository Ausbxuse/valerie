//! The feature columns the shell opens by key: a terminal (`Alt-Space`, a new `term-N` session
//! on the app's own tmux server, started in the window's directory; it closes when its session
//! ends) and the todo column (`Alt-c` opens it, or closes it when open).

use gpui::{App, Context, Window, prelude::*};

use super::column::{Column, Header, State, Tint};
use super::view::Shell;
use crate::agents::code_run::RunInTerminal;
use crate::browser::view::BrowserView;
use crate::files::view::OpenFile;
use crate::shim::host::CdAsked;
use crate::term::here::{Alert, is_shell};
use crate::term::link;
use crate::term::modes::{SendLast, WindowKey};
use crate::term::view::{Exited, TermView};
use crate::todo::view::TodoView;
use crate::typed::Typed;

#[path = "browser_tabs.rs"]
mod browser_tabs;
#[path = "phone.rs"]
mod phone;
#[path = "sent_note.rs"]
pub(super) mod sent_note;

/// A terminal's and the todo column's width, as a share of the window.
const SHARE: f32 = 0.5;

impl Column for TermView {
    fn header(&self, _: &App) -> Header {
        let (program, dir, git) = self.here();
        // iter-864's term caps: the running program, then from 2 s how long it has run; copy
        // mode's position in the state capsule.
        let caps = (!program.is_empty() && !is_shell(program))
            .then(|| program.to_owned())
            .into_iter()
            .chain(self.running())
            .collect();
        let state = self.copy_status().map(|text| State {
            text,
            tint: Tint::Plain,
        });
        let dir = if dir.is_empty() { "~" } else { dir };
        // A remote window: its host after the path (as an agent's), no git from this machine.
        let place = match self.host() {
            Some(host) => format!("{dir} · {}", crate::term::hostname::short(host)),
            None => dir.into(),
        };
        Header {
            caps,
            mode: self.mode_word(),
            place,
            state,
            git: git.cloned(),
            ..Header::default()
        }
    }

    fn icon(&self, _: &App) -> &'static str {
        "col-term"
    }

    fn armed(&self, _: &App) -> Option<std::time::Instant> {
        TermView::armed(self)
    }

    fn preview(&self, n: usize, _: &App) -> Vec<String> {
        self.tail(n)
    }
}

impl Column for BrowserView {
    fn header(&self, _: &App) -> Header {
        BrowserView::header(self)
    }
}

impl Column for TodoView {
    fn header(&self, _: &App) -> Header {
        Header {
            caps: Vec::new(),
            mode: self.mode(),
            place: "~/Valkrie/Home.md".into(),
            state: None,
            ..Header::default()
        }
    }
}

/// The smallest session number no open terminal column uses, from 1.
pub fn free_number(used: &[usize]) -> usize {
    (1..).find(|n| !used.contains(n)).unwrap_or(1)
}

/// A terminal column's number and whether it is new (`true`: a new shell in the window's folder)
/// or a saved column's own session again: the saved number while no open column holds it; else,
/// as for every new column, one that no open column uses and no session on the window's host has
/// (another window's or a closed column's shell is never reused). Only local sessions use this.
pub fn choose(
    saved: Option<usize>,
    open: &[usize],
    on_host: impl FnOnce() -> Vec<usize>,
) -> (usize, bool) {
    if let Some(n) = saved.filter(|n| !open.contains(n)) {
        return (n, false);
    }
    let taken: Vec<usize> = open.iter().copied().chain(on_host()).collect();
    (free_number(&taken), true)
}

impl Shell {
    pub(super) fn new_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_terminal(None, window, cx);
    }

    /// A terminal column: a new shell in the window's folder, or the `saved` column's own
    /// session again (`choose`); its number.
    pub(super) fn open_terminal(
        &mut self,
        saved: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let cwd = self.window_dir(cx);
        let host = self.window_host(cx);
        let open = self.used_terms(host.as_deref());
        let (n, fresh) = match host {
            Some(_) => super::term_numbers::remote_number(saved, &open),
            None => choose(saved, &open, || link::taken_here(link::SERVER)),
        };
        let term = cx.new(|cx| match host {
            Some(h) => TermView::remote(&h, (n, fresh), cwd.as_deref(), window, cx),
            None => TermView::new(&format!("term-{n}"), cwd.as_deref(), window, cx),
        });
        let host = crate::shim::host::wrap(term.clone(), &format!("term-{n}"), window, cx);
        let shown = host.entity_id();
        let exited = cx.subscribe_in(&term, window, move |this, _, _: &Exited, window, cx| {
            this.close_view(shown, window, cx);
        });
        let hint = cx.subscribe_in(&term, window, |this, _, f: &OpenFile, window, cx| {
            this.open_path_at(f.0.clone(), f.1, window, cx);
        });
        let keys = cx.subscribe_in(&term, window, |this, _, k: &WindowKey, window, cx| {
            this.run(k.0, window, cx);
        });
        let last = cx.subscribe_in(&term, window, |this, _, l: &SendLast, window, cx| {
            this.last_command(l, window, cx);
        });
        let cd = cx.subscribe(&host, move |this, _, ask: &CdAsked, cx| {
            this.cd(shown, ask, cx)
        });
        let done = cx.subscribe(&term, move |this, _, _: &Alert, cx| {
            this.alerted(shown, cx);
        });
        let view = cx.subscribe_in(&host, window, |this, _, f: &OpenFile, window, cx| {
            this.open_path_at(f.0.clone(), f.1, window, cx);
        });
        let mut subs = vec![exited, hint, keys, last, cd, done, view];
        subs.extend(Self::takeover_subs(&host, window, cx));
        let id = self.open(Box::new(host), SHARE, subs, window, cx);
        self.terms.push((id, n));
        n
    }

    /// Alt-y: a terminal's last command and output as a card on the window's agent's composer
    /// (named `$ cmd`), the agent column focused to type around it (iter-864's `Alt-y`).
    fn last_command(&mut self, l: &SendLast, window: &mut Window, cx: &mut Context<Self>) {
        let composer = self.agents.read(cx).composer.clone();
        let at = format!("$ {}", l.cmd);
        composer.update(cx, |c, cx| c.quote(at.clone(), l.output.clone(), cx));
        self.sent_note(&at, cx);
        self.strip.focus(super::strip::AGENT);
        self.settle(window, cx);
    }

    /// The terminal `view` rang the bell or finished a long command: its window, when hidden, is
    /// marked in the rail until shown.
    fn alerted(&mut self, view: gpui::EntityId, cx: &mut Context<Self>) {
        let held = |d: &super::desks::Desk<super::deskops::Parked>| {
            d.park.sheets().iter().any(|s| s.sheet.id() == view)
        };
        if let Some(i) = self.desks.list().iter().position(held) {
            self.desks.alert(i);
            cx.notify();
        }
    }

    /// A reply's Run, as iter-864: a new terminal in the window's directory (the agent's folder)
    /// gets its line, without Enter, once its shell is settled.
    pub(super) fn run_in_terminal(
        &mut self,
        run: &RunInTerminal,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let n = self.open_terminal(None, window, cx);
        if let Some(term) = crate::shim::host::term(&format!("term-{n}"), cx) {
            term.update(cx, |t, cx| t.commit(&run.0, cx));
        }
    }

    pub(super) fn toggle_todo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.todo {
            self.strip.close(id);
            return self.settle(window, cx);
        }
        let todo = cx.new(|cx| TodoView::new(window, cx));
        self.todo = Some(self.open(Box::new(todo), SHARE, Vec::new(), window, cx));
    }

    pub(super) fn open_browser(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let browser = cx.new(BrowserView::new);
        let subs = self.browser_subs(&browser, cx);
        self.open(Box::new(browser), SHARE, subs, window, cx);
    }

    /// Links clicked in this window open in its browser column (a new one when there is none).
    pub(super) fn take_links(window: &Window, cx: &mut Context<Self>) {
        let me = cx.entity().downgrade();
        crate::browser::links::on_link(window, cx, move |url, w, cx| {
            let _ = me.update(cx, |shell, cx| shell.open_link(&url, w, cx));
        });
    }

    /// A web link in the browser column; a file (a note's link) as a file, a note found in its vault.
    fn open_link(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (file, line) = crate::term::hints::split_line(url);
        if let Some(path) = crate::editor::wiki::file_of(file) {
            let local = self.window_host(cx).is_none();
            let path = if local {
                crate::editor::wiki::resolve(&path)
            } else {
                path
            };
            return self.open_path_at(path, line, window, cx);
        }
        let found = self.sheets.iter().find_map(|slot| {
            let view = slot.sheet.view().downcast::<BrowserView>().ok()?;
            Some((slot.id, view))
        });
        let (id, browser) = match found {
            Some(found) => found,
            None => {
                let browser = cx.new(BrowserView::new);
                let subs = self.browser_subs(&browser, cx);
                let id = self.open(Box::new(browser.clone()), SHARE, subs, window, cx);
                (id, browser)
            }
        };
        self.strip.focus(id);
        browser.update(cx, |b, cx| b.open_url(url, window, cx));
        self.settle(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{choose, free_number};

    #[test]
    fn terminals_take_the_first_free_number() {
        for (used, want) in [
            (vec![], 1),
            (vec![1, 2], 3),
            (vec![2, 3], 1),
            (vec![1, 3], 2),
        ] {
            assert_eq!(free_number(&used), want, "{used:?}");
        }
    }

    #[test]
    fn a_new_column_never_takes_another_windows_shell() {
        // (saved, open here, sessions on the host) -> (number, new)
        for (saved, open, on_host, want) in [
            (None, vec![], vec![], (1, true)),
            (None, vec![], vec![1], (2, true)),
            (None, vec![1], vec![1, 2], (3, true)),
            (Some(2), vec![1], vec![1, 2], (2, false)),
            (Some(1), vec![1], vec![1, 2], (3, true)),
            (Some(4), vec![], vec![], (4, false)),
        ] {
            assert_eq!(choose(saved, &open, || on_host), want, "{saved:?} {open:?}");
        }
    }
}
