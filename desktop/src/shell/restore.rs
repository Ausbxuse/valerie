//! Session restore in the app: at start every saved window comes back in order, its columns reopened (terminals reattach to
//! their tmux sessions), with its agent and drafts; after a change the session is saved, at most
//! once a second by one deferred task. Each agent keeps its own composer draft.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{Context, Task, Window, prelude::*};
use valerie_proto::AgentId;

use super::deskops::Parked;
use super::remote_open::kept_root;
use super::strip::{AGENT, Strip};
use super::view::Shell;
use crate::agents::attachments::model::Item;
use crate::browser::view::BrowserView;
use crate::session::model::{Kind, Session, Win};
use crate::session::store;
use crate::viewers::view::ViewerView;
use crate::viewers::{Kind as FileKind, kind_of};

/// How long a change waits before it is saved (more changes meanwhile ride along).
const SAVE_AFTER: Duration = Duration::from_secs(1);

/// What the shell keeps for the session between saves.
#[derive(Default)]
pub struct Saver {
    /// The drafts of agents not shown.
    pub(super) drafts: Session,
    /// Their cards (files, pictures, `ga` lines): kept while the app runs, not saved.
    cards: std::collections::HashMap<AgentId, Vec<Item>>,
    /// The agent whose draft the composer holds.
    pub(super) drafted: Option<AgentId>,
    /// The file's text as last saved or loaded.
    saved: String,
    saving: Option<Task<()>>,
    /// Each window's agent's name and folder as last seen (saved, so a gone one shows ended).
    pub(super) known: std::collections::HashMap<AgentId, (String, String)>,
    /// The terminals' folders as last saved (`term_dirs.rs`), and their text.
    pub(super) term_dirs: crate::session::term_dirs::TermDirs,
    pub(super) dirs_saved: String,
}

impl Shell {
    /// Reopens the last run's session; an agent named on the command line is opened instead of
    /// its agent. From then on, changes are saved.
    pub(super) fn start_session(
        &mut self,
        named: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let composer = self.agents.read(cx).composer.clone();
        cx.observe(&composer, |this, _, cx| this.session_changed(cx))
            .detach();
        let Some((session, text)) = store::load() else {
            return;
        };
        self.saver.saved = text;
        self.saver.term_dirs = crate::session::term_dirs::load();
        self.saver.drafts.drafts = session.drafts.clone();
        for (i, win) in session.windows.iter().enumerate() {
            self.restore_window(i, win, window, cx);
        }
        let mut live = self.take_live();
        self.desks.go(session.shown, &mut live);
        self.put_live(live);
        let places = session.places.clone();
        self.agents.update(cx, |v, _| v.set_places(places));
        let shown = session.windows.get(session.shown);
        if let Some(id) = shown.and_then(|w| w.agent.clone()).filter(|_| !named) {
            self.follow_window(id, cx);
        }
        self.settle(window, cx);
    }

    /// A saved window back, after the ones before it (the first in the window there at start):
    /// its agent, folder, name and host, its columns reopened.
    pub(super) fn restore_window(
        &mut self,
        i: usize,
        win: &Win,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let agent_col = win.has_agent_col();
        if i == 0 {
            if !agent_col {
                self.strip = Strip::bare();
                self.sheets.retain(|s| s.id != AGENT);
            }
        } else {
            let fresh = Parked {
                strip: if agent_col {
                    Strip::default()
                } else {
                    Strip::bare()
                },
                sheets: if agent_col {
                    vec![self.agent_slot(cx)]
                } else {
                    Vec::new()
                },
                ..Parked::default()
            };
            let mut live = self.take_live();
            self.desks
                .insert(win.agent.clone(), win.dir.clone(), fresh, &mut live);
            self.put_live(live);
        }
        let shown = self.desks.shown_mut();
        (shown.agent, shown.dir) = (win.agent.clone(), win.dir.clone());
        (shown.name, shown.root) = (win.name.clone(), win.root.clone());
        // the saved host is the agent's unless one was picked: only a picked one is kept (a
        // window's session is its picked machine, iter-864's shell_host)
        let picked = |h: &String| win.agent.as_ref().is_none_or(|a| a.host != *h);
        shown.host = win.host.clone().filter(picked);
        if let (Some(id), Some(name), Some(cwd)) = (&win.agent, &win.agent_name, &win.agent_cwd) {
            (self.saver.known).insert(id.clone(), (name.clone(), cwd.clone()));
        }
        self.shell_due = win.shell_due;
        let mut widths = Vec::new();
        let mut focus = 0;
        for (at, col) in win.cols.iter().enumerate() {
            if self.reopen(&col.kind, window, cx) {
                if at <= win.focus {
                    focus = widths.len();
                }
                widths.push((col.share, col.max));
            }
        }
        self.strip.set_widths(&widths, focus);
        (self.strip.views.n, self.strip.views.arr) = (win.views, win.arrangement);
    }

    /// Opens a saved column; false when it can't come back.
    fn reopen(&mut self, kind: &Kind, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match kind {
            Kind::Agent => true,
            Kind::Term(name) => {
                let n = name.strip_prefix("term-").and_then(|n| n.parse().ok());
                // made again where it last was if its tmux session is gone: for that moment
                // the window's folder
                let saved = self.restore_dir(name, cx);
                let was = saved.map(|d| self.desks.shown_mut().root.replace(d));
                self.open_terminal(n, window, cx);
                if let Some(was) = was {
                    self.desks.shown_mut().root = was;
                }
                true
            }
            Kind::Todo if self.todo.is_none() => {
                self.toggle_todo(window, cx);
                true
            }
            Kind::Todo => false,
            Kind::Editor(files) => {
                for file in files {
                    self.open_path(file.into(), window, cx);
                }
                self.editor.is_some()
            }
            Kind::Viewer(path) => {
                self.reopen_viewer(path.into(), window, cx);
                true
            }
            Kind::Browser(url) => {
                let browser = cx.new(BrowserView::new);
                let subs = self.browser_subs(&browser, cx);
                self.open(Box::new(browser.clone()), 0.5, subs, window, cx);
                browser.update(cx, |b, cx| b.open_url(url, window, cx));
                true
            }
        }
    }

    /// A viewer column; a typst file's is the one Alt-v opened beside the editor. In a window on
    /// another host, the host's file is read again (a picture by its kept copy's path).
    fn reopen_viewer(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let typst =
            kind_of(&path) == Some(FileKind::Typst) || path.extension().is_some_and(|s| s == "tex");
        if let Some(host) = self.window_host(cx) {
            return match path.strip_prefix(kept_root(&host)) {
                Ok(rel) => self.open_remote(host, Path::new("/").join(rel), None, window, cx),
                Err(_) if typst => {
                    self.view_beside_remote(host, path.to_string_lossy().into(), window, cx)
                }
                Err(_) => self.open_path(path, window, cx),
            };
        }
        if !typst {
            return self.open_path(path, window, cx);
        }
        let viewer = ViewerView::open(path.clone(), window, cx);
        let subs = self.viewer_subs(&viewer, window, cx);
        let id = self.open(Box::new(viewer.clone()), 0.5, subs, window, cx);
        self.viewer = Some((id, viewer, path.to_string_lossy().into_owned()));
    }

    /// Something the session holds may have changed: gives the shown agent its own draft, and
    /// saves within a second unless a save is already on its way.
    pub(super) fn session_changed(&mut self, cx: &mut Context<Self>) {
        self.swap_draft(cx);
        if self.saver.saving.is_some() {
            return;
        }
        self.saver.saving = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let _ = this.update(cx, |this, cx| this.save(cx));
        }));
    }

    /// Saves at once, on this thread: the app is about to exec a new build.
    pub(super) fn save_now(&mut self, cx: &mut Context<Self>) {
        let text = self.snapshot(cx).to_json();
        if let Err(e) = store::save(&text) {
            eprintln!("session: can't save before restarting: {e}");
        }
        self.save_term_dirs(true, cx);
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        self.saver.saving = None;
        self.save_term_dirs(false, cx);
        let text = self.snapshot(cx).to_json();
        if text != self.saver.saved {
            self.saver.saved = text.clone();
            cx.background_spawn(async move { store::save(&text) })
                .detach();
        }
    }

    /// Another agent opened: the composer's text and cards go with the agent they were meant for,
    /// and the new one's draft comes back.
    fn swap_draft(&mut self, cx: &mut Context<Self>) {
        let open = self.agents.read(cx).state().open.clone();
        if open == self.saver.drafted {
            return;
        }
        let new = (open.as_ref()).map_or_else(String::new, |id| self.saver.drafts.take_draft(id));
        let cards = (open.as_ref()).and_then(|id| self.saver.cards.remove(id));
        let composer = self.agents.read(cx).composer.clone();
        let (old, left) = composer.update(cx, |c, cx| {
            let old = c.composer.take();
            c.composer.restore(new);
            let left = c.attached.swap(cards.unwrap_or_default());
            cx.notify();
            (old, left)
        });
        if let Some(was) = self.saver.drafted.take() {
            self.saver.drafts.set_draft(&was, old);
            if !left.is_empty() {
                self.saver.cards.insert(was, left);
            }
        }
        self.saver.drafted = open;
    }

    /// Opens a window's agent; one not listed (gone since it was saved) shows as ended.
    pub(super) fn follow_window(&mut self, id: AgentId, cx: &mut Context<Self>) {
        let was = self.saver.known.get(&id).cloned();
        self.agents.update(cx, |v, cx| {
            v.follow(id.clone(), cx);
            if let Some((name, cwd)) = was {
                let status = valerie_proto::Status::Idle;
                let agent = valerie_proto::Agent {
                    host: id.host.clone(),
                    pid: id.pid,
                    name,
                    cwd,
                    status,
                    last: Vec::new(),
                };
                v.show_ended(agent, cx);
            }
        });
    }
}
