//! The shown window's rename and change-directory fields (iter-864 `prefix ,` and "Window: change directory") opened on the picker sheet, and what their Enter does: the window's name in the rail, the bars and the minimap; its folder for the terminals started after (running ones stay; on a remote window the folder is on its host).

use gpui::{Context, Window, prelude::*};

use super::overlay::Overlay;
use super::view::Shell;
use crate::picker::view::{Mode, PickerEvent, PickerView};
use crate::picker::winfield::{self, Field};
use crate::shim::host::CdAsked;
use crate::shim::plan::{done_json, refused_json};
use std::io::Write;

impl Shell {
    /// The field over the window, its query `query` and rows `items`.
    pub(super) fn open_field(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let (items, query) = match field {
            Field::Rename => (Vec::new(), self.window_name(cx)),
            Field::Dir { remote } => (self.dir_items(remote, cx), String::new()),
        };
        let view = cx.new(|cx| PickerView::field(field, items, &query, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, ev: &PickerEvent, window, cx| {
            this.close_overlay(window, cx);
            if let PickerEvent::Picked(item) = ev {
                this.go(item.go.clone(), window, cx);
            }
        });
        let mode = Mode::Field(field);
        self.overlay = Some(Overlay::Picker {
            view,
            mode,
            _sub: sub,
        });
        cx.notify();
    }

    /// "Window: change directory": the folders, on the window's own machine.
    pub(super) fn open_dir_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let remote = self.window_host(cx).is_some();
        self.open_field(Field::Dir { remote }, window, cx);
    }

    /// This window's folder first, then the other windows' (theirs given, or their agent's).
    fn dir_items(&self, remote: bool, cx: &gpui::App) -> Vec<crate::picker::item::Item> {
        let list = &self.agents.read(cx).state().list;
        let mut dirs: Vec<String> = self.window_dir(cx).into_iter().collect();
        for d in self.desks.list() {
            let agent = d.agent.as_ref();
            let cwd = agent.and_then(|id| list.iter().find(|a| a.id() == *id));
            let dir = d.root.clone().or(d.dir.clone());
            dirs.extend(dir.or(cwd.map(|a| a.cwd.clone())));
        }
        let home = std::env::var("HOME").unwrap_or_default();
        winfield::dir_items(&dirs, remote, &home)
    }

    /// The rename field's Enter; an agent's window renames its tmux window too, on the agent's
    /// machine (iter-864: so tmux and the other apps show the new name).
    pub(super) fn rename_window(&mut self, name: String, cx: &mut Context<Self>) {
        if let Some(id) = self.desks.shown_mut().agent.clone() {
            let path = id.route(&valerie_proto::routes::rename(id.pid));
            let body = serde_json::json!({ "name": name });
            cx.background_spawn(async move {
                if let Err(why) = crate::client::post(&path, body) {
                    eprintln!("valerie: rename: {why}");
                }
            })
            .detach();
        }
        self.desks.shown_mut().name = Some(name);
        self.session_changed(cx);
        cx.notify();
    }

    /// The change-directory field's Enter. The window keeps the name it shows (iter-864: a
    /// window's name never follows its folder).
    pub(super) fn move_window_dir(&mut self, dir: String, cx: &mut Context<Self>) {
        let name = self.window_name(cx);
        let shown = self.desks.shown_mut();
        if shown.name.is_none() && shown.agent.is_none() {
            shown.name = Some(name);
        }
        shown.root = Some(dir);
        self.session_changed(cx);
        cx.notify();
    }

    /// `valerie cd [DIR]` from the terminal column `term`: DIR becomes the window's folder, as
    /// the change-directory field's Enter; the answer is the folder. A terminal of a window not
    /// shown is refused.
    pub(super) fn cd(&mut self, term: gpui::EntityId, ask: &CdAsked, cx: &mut Context<Self>) {
        let shown = self
            .sheets
            .iter()
            .any(|s| s.sheet.view().entity_id() == term);
        let mut conn = &ask.conn;
        if !shown {
            let _ = writeln!(conn, "{}", refused_json());
            return;
        }
        if let Some(dir) = &ask.dir {
            self.move_window_dir(dir.clone(), cx);
        }
        let _ = writeln!(conn, "{}", done_json(0, self.window_dir(cx).as_deref()));
    }
}
