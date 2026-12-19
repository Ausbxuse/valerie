//! The window's keys: a chord becomes `keymap`'s action, run here (or by the picker's rows);
//! while an overlay is open only its own chord and Close reach the shell, which close it.

use gpui::{Context, KeyDownEvent, Window};
use valerie_proto::AgentId;

use super::keymap::{self, Action, Chord};
use super::overlay::Overlay;
use super::strip::AGENT;
use super::view::Shell;
use crate::keys::log;
use crate::picker::item::{Go, Kind};
use crate::picker::view::Mode;
use crate::picker::winfield::Field;

impl Shell {
    pub(super) fn key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.updater.update(cx, |u, cx| u.key(window, cx));
        if event.keystroke.key == "escape" && self.rail_cancel(window, cx) {
            cx.stop_propagation();
            return;
        }
        crate::editor::spare::rest(cx);
        if self.prefix_key(event, window, cx) {
            cx.stop_propagation();
            return;
        }
        // The Keys page waiting for a chord gets it, one the window has included.
        if let Some(Overlay::Settings { view, .. }) = &self.overlay
            && view.read(cx).waits_for_chord()
        {
            return;
        }
        let k = &event.keystroke;
        let chord = Chord {
            key: &k.key,
            alt: k.modifiers.alt,
            shift: k.modifiers.shift,
            ctrl: k.modifiers.control,
            platform: k.modifiers.platform,
        };
        let col = self.strip.focused();
        // Alt-Space on the agent column goes back to the column used last (iter-864's drawer
        // key, his tmux M-Space), and opens a terminal when there is none to go back to (a
        // window whose shell was closed); Alt-Shift-Space is always a new terminal.
        let others = self.strip.ids().any(|id| id != AGENT);
        let back = col == AGENT && others && k.key == "space" && !k.modifiers.shift;
        let action = keymap::action(chord).map(|a| match a {
            Action::NewTerminal if back => Action::ToggleAgent,
            a => a,
        });
        log::note(|| format!("  shell: {action:?} (focused column {col:?})"));
        let Some(action) = action else {
            if self.empty_key(k, window, cx) {
                cx.stop_propagation();
            }
            return;
        };
        if event.is_held && !keymap::repeats(action) {
            cx.stop_propagation();
            return;
        }
        // The views chooser stays for views keys; any other key closes it.
        self.chooser_off(action);
        let open = self.overlay.as_ref().map(|o| o.action());
        if let Some(open) = open.filter(|o| !matches!(o, Action::Views(_))) {
            // The overview walks on Alt-Tab itself.
            if open == Action::Overview {
                return;
            }
            if action == open || action == Action::Close {
                cx.stop_propagation();
                self.close_overlay(window, cx);
            }
            return;
        }
        cx.stop_propagation();
        self.run(action, window, cx);
    }

    /// Carries out a window action, from its key or the palette.
    pub(super) fn run(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if self.split_first(action, window, cx) {
            return;
        }
        match action {
            Action::NextWindow => self.step_window(1, window, cx),
            Action::PrevWindow => self.step_window(-1, window, cx),
            Action::Waiting => self.waiting(window, cx),
            Action::AgentTerminal => self.agent_terminal(window, cx),
            Action::Peek => self.peek(window, cx),
            Action::Origin => self.back_to_origin(window, cx),
            Action::NewTask => self.open_new_task(window, cx),
            Action::NewTerminal => self.new_terminal(window, cx),
            Action::TerminalDrawer => self.drawer(window, cx),
            Action::Todo => self.toggle_todo(window, cx),
            Action::GotoOpen => self.open_picker(Mode::Anything, window, cx),
            Action::PaletteOpen => self.open_picker(Mode::Palette, window, cx),
            Action::AgentNav => self.open_nav(window, cx),
            Action::KeysHelp => self.toggle_keys(window, cx),
            Action::SettingsOpen => self.open_settings(window, cx),
            Action::Emoji => self.open_picker(Mode::Scope(Kind::Emoji), window, cx),
            Action::Viewer => self.toggle_viewer(window, cx),
            Action::Browser => self.open_browser(window, cx),
            Action::Files => self.open_files(window, cx),
            Action::Desk(n) => {
                if let Some(n) = self.key_window(n) {
                    self.go_desk(n, window, cx);
                }
            }
            Action::Session(n) => self.go_session(n, window, cx),
            Action::MoveDesk(n) => self.move_desk(n, cx),
            Action::DeskBefore => self.desk_before(window, cx),
            Action::Overview => self.open_overview(window, cx),
            Action::NewDesk => self.new_bare_desk(true, None, window, cx),
            Action::NewEmptyDesk => self.new_bare_desk(false, None, window, cx),
            Action::ShellHost => self.open_picker(Mode::Hosts, window, cx),
            Action::CloseDesk => self.ask_close(window, cx),
            Action::RenameWindow => self.open_field(Field::Rename, window, cx),
            Action::WindowDir => self.open_dir_field(window, cx),
            Action::RestartNow => self.updater.update(cx, |u, cx| u.restart_now(cx)),
            Action::ImportOld => self.import_old(window, cx),
            Action::PhoneSelection | Action::PhoneClipboard | Action::PhoneFile => {
                self.phone_action(action, cx)
            }
            Action::Views(_) => self.views_key(action, window, cx),
            _ => {
                self.strip.apply(action);
                self.settle(window, cx);
            }
        }
    }

    /// Alt-/: the agent column, its composer typing (iter-864 dropped the sheet over the work:
    /// the agent and the work never show at once); a window without an agent does nothing.
    fn peek(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.strip.ids().any(|id| id == AGENT) {
            return;
        }
        self.strip.focus(AGENT);
        self.settle(window, cx);
        let composer = self.agents.read(cx).composer.clone();
        composer.update(cx, |c, cx| c.compose(window, cx));
    }

    /// Alt-s on the agent column: its thread ↔ the agent's terminal; elsewhere nothing.
    fn agent_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.strip.focused() == AGENT {
            self.agent_column.update(cx, |c, cx| c.toggle(window, cx));
        }
    }

    /// Where a picked row goes.
    pub(super) fn go(&mut self, go: Go, window: &mut Window, cx: &mut Context<Self>) {
        match go {
            Go::Run(action) => self.run(action, window, cx),
            Go::Window(n) => self.go_desk(n, window, cx),
            Go::Agent(id) => self.show_agent(id, window, cx),
            Go::Column(id) => {
                self.strip.focus(id);
                self.settle(window, cx);
            }
            Go::Outline(id, i) => self.outline_go(id, i, window, cx),
            Go::Tab(id, n) => {
                self.show_tab(id, n, cx);
                self.strip.focus(id);
                self.settle(window, cx);
            }
            Go::File(path) => self.open_path(path, window, cx),
            Go::Line(path, line) => self.open_path_at(path, Some(line), window, cx),
            Go::Resume(past) => self.resume_past(*past, window, cx),
            Go::Read(past) => self.read_past(*past, window, cx),
            Go::Host(host) => self.new_bare_desk(true, Some(host), window, cx),
            Go::Rename(name) => self.rename_window(name, cx),
            Go::Dir(dir) => self.move_window_dir(dir, cx),
            // the picker handles these itself (a patch opened, a checkout asked)
            Go::Commit(_) | Go::Branch(_) | Go::Stash(_) => {}
            Go::BufLine(..) | Go::Help(_) | Go::Keys(_) | Go::Media(_) => {
                self.editor_go(go, window, cx)
            }
            Go::Emoji(emoji) => self.type_emoji(emoji, window, cx),
        }
    }

    /// Opens the agent in the agent column and focuses it; an agent with a window of its own
    /// shows that window.
    pub(super) fn show_agent(&mut self, id: AgentId, window: &mut Window, cx: &mut Context<Self>) {
        if self.desk_of(&id, window, cx) {
            return;
        }
        self.desks.set_agent(id.clone());
        self.agents.update(cx, |v, cx| v.follow(id, cx));
        self.strip.focus(AGENT);
        self.settle(window, cx);
    }
}
