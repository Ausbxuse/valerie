//! The sheets over the window: go to anything and the palette (`PickerView`), and the agent
//! navigator (`AgentNav`), kept up to date with the agent list. Drawn last, over everything.

use gpui::{AnyView, Context, Div, Entity, Subscription, Window, div, prelude::*, px};
use valerie_proto::AgentId;

use super::closeask::CloseAsk;
use super::keymap::Action;
use super::view::Shell;
use crate::inbox::view::InboxView;
use crate::newtask::view::NewTaskView;
use crate::picker::item::{Item, Kind};
use crate::picker::nav_view::{AgentNav, NavEvent};
use crate::picker::view::{Mode, PickerEvent, PickerView};
use crate::picker::winfield::Field;
use crate::picker::{files, recent_files};
use crate::settings::{SettingsEvent, SettingsView};
use crate::theme::size;

pub enum Overlay {
    Picker {
        view: Entity<PickerView>,
        mode: Mode,
        _sub: Subscription,
    },
    Nav {
        view: Entity<AgentNav>,
        _subs: [Subscription; 2],
    },
    Inbox {
        view: Entity<InboxView>,
        _sub: Subscription,
    },
    NewTask {
        view: Entity<NewTaskView>,
        _sub: Subscription,
    },
    Ask {
        view: Entity<CloseAsk>,
        _sub: Subscription,
    },
    Settings {
        view: Entity<SettingsView>,
        _sub: Subscription,
    },
    Overview {
        view: Entity<crate::overview::view::OverviewView>,
        _sub: Subscription,
    },
    Views {
        view: Entity<crate::views::chooser::Chooser>,
    },
}

impl Overlay {
    /// The one layer every sheet is drawn in, out of the shell's flow: iter-864's stage (the
    /// window less the rail, the system bar and `right`, the keys panel), so a sheet centres
    /// over the columns and the rail, bar and panel keep their places beside it. The close
    /// question is centred over the whole window, as iter-864's.
    pub fn layer(&self, right: f32) -> Div {
        if let Overlay::Ask { .. } = self {
            return div().absolute().inset_0().child(self.view());
        }
        div()
            .absolute()
            .top_0()
            .left(px(size::RAIL_W()))
            .right(px(right))
            .bottom(px(size::BAR_H()))
            .child(self.view())
    }

    pub fn view(&self) -> AnyView {
        match self {
            Overlay::Picker { view, .. } => view.clone().into(),
            Overlay::Nav { view, .. } => view.clone().into(),
            Overlay::Inbox { view, .. } => view.clone().into(),
            Overlay::NewTask { view, .. } => view.clone().into(),
            Overlay::Ask { view, .. } => view.clone().into(),
            Overlay::Settings { view, .. } => view.clone().into(),
            Overlay::Overview { view, .. } => view.clone().into(),
            Overlay::Views { view } => view.clone().into(),
        }
    }

    /// The action that opened it: its chord again closes it.
    pub fn action(&self) -> Action {
        match self {
            Overlay::Picker {
                mode: Mode::Scope(Kind::Emoji),
                ..
            } => Action::Emoji,
            Overlay::Picker {
                mode:
                    Mode::Anything
                    | Mode::Agents
                    | Mode::Files
                    | Mode::Grep
                    | Mode::Recent
                    | Mode::Media
                    | Mode::Scope(_),
                ..
            } => Action::GotoOpen,
            Overlay::Picker {
                mode: Mode::Palette,
                ..
            } => Action::PaletteOpen,
            Overlay::Picker {
                mode: Mode::Hosts, ..
            } => Action::ShellHost,
            Overlay::Picker {
                mode: Mode::Field(Field::Rename),
                ..
            } => Action::RenameWindow,
            Overlay::Picker {
                mode: Mode::Field(_),
                ..
            } => Action::WindowDir,
            Overlay::Nav { .. } => Action::AgentNav,
            Overlay::Inbox { .. } => Action::Waiting,
            Overlay::NewTask { .. } => Action::NewTask,
            Overlay::Ask { .. } => Action::CloseDesk,
            Overlay::Settings { .. } => Action::SettingsOpen,
            Overlay::Overview { .. } => Action::Overview,
            Overlay::Views { .. } => Action::Views(crate::views::model::Op::Next),
        }
    }
}

impl Shell {
    /// A picker or the new-task sheet is open: the focused column's header says FIND, as
    /// iter-864's.
    pub(super) fn finding(&self) -> bool {
        let sheet = self.overlay.as_ref();
        sheet.is_some_and(|o| matches!(o, Overlay::Picker { .. } | Overlay::NewTask { .. }))
    }

    pub(super) fn open_picker(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let host = self.window_host(cx);
        let recent = match mode {
            Mode::Media => Vec::new(),
            _ => recent_files::recent_in(host.as_deref()),
        };
        self.open_picker_on(
            mode,
            recent.into_iter().map(Item::recent).collect(),
            window,
            cx,
        );
    }

    /// The picker with `recent` as its recent files.
    pub(super) fn open_picker_on(
        &mut self,
        mode: Mode,
        recent: Vec<Item>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focused = self.strip.focused();
        let mut items: Vec<Item> = self
            .headers(cx)
            .iter()
            .map(|(id, h)| Item::column(*id, h, *id == focused))
            .collect();
        items.extend(self.window_rows(cx));
        items.extend(self.browser_tabs(cx));
        let state = self.agents.read(cx).state();
        let list = &state.list;
        items.extend(list.iter().map(Item::agent));
        if mode == Mode::Hosts {
            let here = crate::term::link::this_machine();
            items.extend(crate::picker::hosts::items(&here, &state.hosts, list));
        }
        if let Some((_, ed)) = self.shown_editor(cx) {
            let bufs = ed
                .read(cx)
                .buffers()
                .0
                .iter()
                .filter(|b| !b.path.is_empty());
            items.extend(bufs.map(|b| Item::buffer(&b.path, b.modified)));
        }
        let host = self.window_host(cx);
        let shell = self.focused_term_dir().filter(|_| host.is_none());
        let dir = shell.or_else(|| self.window_dir(cx));
        let cwds = list.iter().map(|a| a.cwd.clone());
        let mut roots = files::window_roots(dir.as_deref(), host.as_deref(), cwds);
        let here = roots.first().filter(|_| host.is_none()).cloned();
        let mut dir = dir.map(Into::into).or(here);
        // the editor's file's folder and its project, as iter-864's `current_dir` (Alt-p too)
        if let Some(ed) = self.editor_dir(host.as_deref(), cx) {
            roots = files::window_roots(ed.to_str(), host.as_deref(), Vec::new());
            dir = Some(ed);
        }
        // the recent files alone, or the media here: no walk, nor another host's list
        if mode == Mode::Recent {
            roots.clear();
        }
        let listed = !matches!(mode, Mode::Recent | Mode::Media);
        let view = cx.new(|cx| PickerView::new(items, roots, recent, mode, window, cx));
        view.update(cx, |v, cx| v.look_in(dir, host, listed, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, ev: &PickerEvent, window, cx| {
            if let PickerEvent::Want(name) = ev {
                return this.want_rows(name, cx);
            }
            this.close_overlay(window, cx);
            if let PickerEvent::Quickfix(rows) = ev {
                this.quickfix(rows, window, cx);
            }
            if let PickerEvent::Picked(item) = ev {
                this.go(item.go.clone(), window, cx);
            }
        });
        self.overlay = Some(Overlay::Picker {
            view: view.clone(),
            mode,
            _sub: sub,
        });
        view.update(cx, |v, cx| v.follow_scope(cx));
        cx.notify();
    }

    pub(super) fn open_nav(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_nav_for(Shell::show_agent, window, cx);
    }

    /// The navigator; the picked agent goes to `then` (shown, or a new window's).
    pub(super) fn open_nav_for(
        &mut self,
        then: fn(&mut Shell, AgentId, &mut Window, &mut Context<Shell>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let agents = self.agents.read(cx).state();
        let (list, open) = (agents.list.clone(), agents.open.clone());
        let view = cx.new(|cx| AgentNav::new(list, open, window, cx));
        let picked = cx.subscribe_in(&view, window, move |this, _, ev: &NavEvent, window, cx| {
            this.close_overlay(window, cx);
            if let NavEvent::Open(id) = ev {
                then(this, id.clone(), window, cx);
            }
        });
        let nav = view.downgrade();
        let listed = cx.observe(&self.agents, move |_, agents, cx| {
            let list = agents.read(cx).state().list.clone();
            let _ = nav.update(cx, |nav, cx| nav.set_agents(list, cx));
        });
        self.overlay = Some(Overlay::Nav {
            view,
            _subs: [picked, listed],
        });
        cx.notify();
    }

    /// `Ctrl-,`: the settings sheet.
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| SettingsView::new(window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, _: &SettingsEvent, window, cx| {
            this.close_overlay(window, cx);
        });
        self.overlay = Some(Overlay::Settings { view, _sub: sub });
        cx.notify();
    }

    /// Closes the overlay; the focused column takes the keys again.
    pub(super) fn close_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.overlay = None;
        self.settle(window, cx);
    }
}
