//! The windows in the shell: `Alt-q`…`Alt-t` show window 1–5, `Alt-;` the one before,
//! `Alt-Shift-q`…`t` move the shown one there, `Alt-o` steps to a waiting agent's and
//! `Alt-Shift-o` goes back where those steps began, `Alt-Enter` a new one for an agent picked in
//! the navigator, `Alt-Shift-a` closes the shown one once asked. Switching swaps the shown window's
//! columns with the parked ones; a new window gets its shell beside its agent (`window_shell.rs`).

use gpui::{Context, Window, prelude::*};
use valerie_proto::{AgentId, Status};

use super::closeask::{Answer, CloseAsk};
use super::overlay::Overlay;
use super::strip::{AGENT, ColId, Strip};
use super::view::{Shell, Slot};
use crate::editor::view::EditorView;
use crate::viewers::view::ViewerView;

#[path = "reclaim.rs"]
mod reclaim;
#[path = "window_shell.rs"]
mod window_shell;

/// A window's columns, as the shell holds the shown one's.
#[derive(Default)]
pub struct Parked {
    pub(super) strip: Strip,
    pub(super) sheets: Vec<Slot>,
    pub(super) todo: Option<ColId>,
    pub(super) terms: Vec<(ColId, usize)>,
    pub(super) editor: Option<(ColId, gpui::Entity<EditorView>)>,
    pub(super) viewer: Option<(ColId, gpui::Entity<ViewerView>, String)>,
    pub(super) viewers: Vec<(ColId, std::path::PathBuf)>,
    /// Made and not yet given its shell (`window_shell.rs`).
    pub(super) shell_due: bool,
}

impl Parked {
    pub fn strip(&self) -> &Strip {
        &self.strip
    }

    pub(super) fn sheets(&self) -> &[Slot] {
        &self.sheets
    }
}

impl Shell {
    pub(super) fn take_live(&mut self) -> Parked {
        Parked {
            strip: std::mem::take(&mut self.strip),
            sheets: std::mem::take(&mut self.sheets),
            todo: self.todo.take(),
            terms: std::mem::take(&mut self.terms),
            editor: self.editor.take(),
            viewer: self.viewer.take(),
            viewers: std::mem::take(&mut self.viewers),
            shell_due: std::mem::take(&mut self.shell_due),
        }
    }

    pub(super) fn put_live(&mut self, p: Parked) {
        self.strip = p.strip;
        self.sheets = p.sheets;
        self.todo = p.todo;
        self.terms = p.terms;
        self.editor = p.editor;
        self.viewer = p.viewer;
        self.viewers = p.viewers;
        self.shell_due = p.shell_due;
    }

    /// The agent column, as each window has it: the conversation, or its agent's pane (`Alt-s`,
    /// `/login`), the same column the first window has.
    pub(super) fn agent_slot(&self, cx: &mut Context<Self>) -> Slot {
        let sheet: Box<dyn super::column::Sheet> = Box::new(self.agent_column.clone());
        let (observe, head) = sheet.observe(cx);
        Slot {
            id: AGENT,
            sheet,
            head,
            _subs: vec![observe],
        }
    }

    /// Every live agent has a window (iter-864: each agent's tmux window); at start the empty
    /// first window takes the first agent and shows it.
    pub(super) fn adopt_agents(&mut self, cx: &mut Context<Self>) {
        self.reclaim_agents(cx);
        let list = self.agents.read(cx).state().list.clone();
        self.asks.follow(&list, cx, |shell| &mut shell.asks);
        let state = self.agents.read(cx).state();
        let mut ids: Vec<AgentId> = state.list.iter().map(|a| a.id()).collect();
        // The agent already open (asked for by name, or restored) is the shown window's.
        if let Some(at) = state
            .open
            .as_ref()
            .and_then(|o| ids.iter().position(|i| i == o))
        {
            let open = ids.remove(at);
            ids.insert(0, open);
        }
        let missing = ids.iter().filter(|a| self.desks.find(a).is_none()).count();
        if missing == 0 {
            return;
        }
        let mut fresh: Vec<Parked> = (0..missing)
            .map(|_| Parked {
                sheets: vec![self.agent_slot(cx)],
                shell_due: true,
                ..Parked::default()
            })
            .collect();
        if let Some(first) = self.desks.adopt(&ids, || fresh.pop().unwrap_or_default()) {
            self.agents.update(cx, |a, cx| a.follow(first, cx));
            self.shell_due = true;
        }
    }

    /// The shown window's directory: the one it was made in, else its agent's.
    pub(super) fn window_dir(&self, cx: &gpui::App) -> Option<String> {
        let shown = &self.desks.list()[self.desks.at()];
        if let Some(dir) = shown.root.as_ref().or(shown.dir.as_ref()) {
            return Some(dir.clone());
        }
        let agent = self.desks.list()[self.desks.at()].agent.as_ref()?;
        let state = self.agents.read(cx).state();
        let found = state.list.iter().find(|a| &a.id() == agent);
        found.map(|a| a.cwd.clone())
    }

    /// The machine the shown window's shells run on when it isn't this one (iter-864
    /// `window_host`): the picked host, else its agent's.
    pub(super) fn window_host(&self, cx: &gpui::App) -> Option<String> {
        let here = crate::term::link::this_machine();
        let host = match (self.desks.host(), self.shown_agent(cx)) {
            (Some(h), _) => h.to_string(),
            (None, Some(agent)) => agent.host.clone(),
            // at start, before the agents are listed: where the window's saved agent runs
            (None, None) if self.desks.dir().is_none() => self.desks.list()[self.desks.at()]
                .agent
                .as_ref()?
                .host
                .clone(),
            (None, None) => return None,
        };
        let alias = crate::term::remote::alias(&host);
        (!alias.is_empty() && alias != here).then(|| alias.to_string())
    }

    /// `Alt-;`: the window shown before this one.
    pub(super) fn desk_before(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = self.desks.before() {
            self.go_desk(to, window, cx);
        }
    }

    /// Shows window `to` (from 0) and its agent.
    pub(super) fn go_desk(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        let mut live = self.take_live();
        let moved = self.desks.go(to, &mut live);
        self.put_live(live);
        if moved {
            self.switched(window, cx);
        }
    }

    /// A step of the `Alt-o` chain: the agent's window, on its agent column; the first step
    /// remembers the window it left (`Alt-Shift-o`).
    pub(super) fn chain_step(&mut self, id: AgentId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(to) = self.desks.find(&id) else {
            return self.show_agent(id, window, cx);
        };
        let mut live = self.take_live();
        let moved = self.desks.visit(to, &mut live);
        self.put_live(live);
        if moved {
            self.switched(window, cx);
        }
        self.strip.focus(AGENT);
        self.settle(window, cx);
    }

    /// `Alt-Shift-o`: back to the window the `Alt-o` chain began on, its columns as they were.
    pub(super) fn back_to_origin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut live = self.take_live();
        let moved = self.desks.back_to_origin(&mut live);
        self.put_live(live);
        if moved {
            self.switched(window, cx);
        }
    }

    /// The window that has this agent, shown; false when none has it.
    pub(super) fn desk_of(&mut self, id: &AgentId, w: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.desks.find(id) {
            Some(at) if at != self.desks.at() => {
                self.go_desk(at, w, cx);
                true
            }
            _ => false,
        }
    }

    /// `Alt-Enter` (iter-864 deskmade.rs): a new window without an agent in the focused
    /// terminal's current folder (else this window's directory), its one column a shell; `Alt-Shift-n` the same without the shell.
    /// With a picked `host` (the hosts picker), its shells run on that machine.
    pub(super) fn new_bare_desk(
        &mut self,
        shell: bool,
        host: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dir = self.focused_term_dir().or_else(|| self.window_dir(cx));
        let dir = dir.unwrap_or_else(|| "~".into());
        let fresh = Parked {
            strip: Strip::bare(),
            ..Parked::default()
        };
        let mut live = self.take_live();
        self.desks.add_bare(dir, fresh, &mut live);
        self.desks.set_host(host);
        self.put_live(live);
        self.switched(window, cx);
        if shell {
            self.new_terminal(window, cx);
            self.strip.set_widths(&[(1.0, false)], 0);
            self.settle(window, cx);
        }
    }

    /// `Alt-Shift-q`…: the shown window to the `to`-th place of its machine's rail (the last
    /// when past it), its tmux window along.
    pub(super) fn move_desk(&mut self, to: usize, cx: &mut Context<Self>) {
        let last = self.rail_windows().last().copied();
        if let Some(to) = self.key_window(to).or(last) {
            self.place_window(self.desks.at(), to, cx);
        }
    }

    /// `Alt-Shift-a`: the card asking to close the shown window; the last one stays.
    pub(super) fn ask_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.desks.list().len() < 2 {
            return;
        }
        let agent = self.shown_agent(cx);
        let name = self.window_name(cx);
        let working = agent.is_some_and(|a| a.status == Status::Busy);
        let view = cx.new(|cx| CloseAsk::new(name, working, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, answer: &Answer, window, cx| {
            this.close_overlay(window, cx);
            if let Answer::Close = answer {
                this.close_desk(window, cx);
            }
        });
        self.overlay = Some(Overlay::Ask { view, _sub: sub });
        cx.notify();
    }

    fn close_desk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let here = super::sessions::session_of(&self.desks.list()[self.desks.at()]);
        let mut live = self.take_live();
        self.desks
            .close(&mut live, |d| super::sessions::session_of(d) == here);
        self.put_live(live);
        self.switched(window, cx);
    }

    /// After a switch, a cut (iter-864; nothing slides): the window's agent in its column, its
    /// sheets and the minimap's frame snapped into place.
    fn switched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let agent = self.desks.list()[self.desks.at()].agent.clone();
        if let Some(id) = agent {
            self.follow_window(id, cx);
        }
        self.stage_w = None;
        self.settle(window, cx);
        self.window_shell(window, cx);
        self.session_changed(cx);
        if let Some(dir) = self.window_dir(cx) {
            let host = self.window_host(cx);
            crate::picker::files::ahead(crate::picker::git::At {
                dir: dir.into(),
                host,
            });
        }
    }
}
