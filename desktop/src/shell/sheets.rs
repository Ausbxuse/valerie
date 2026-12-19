//! The inbox (`Alt-o` with two or more agents waiting) and the new-task sheet (`Alt-i`) opened
//! over the window; what they answer opens the agent or closes the sheet; a past session resumed.

use gpui::{Context, Window, prelude::*};
use valerie_proto::Status;
use valerie_proto::past::Past;

use super::overlay::Overlay;
use super::pick;
use super::view::Shell;
use crate::inbox::view::{InboxEvent, InboxView};
use crate::newtask::view::{NewTaskEvent, NewTaskView};
use crate::picker;

impl Shell {
    /// `Alt-o`: the one agent waiting, or the inbox when two or more wait.
    pub(super) fn waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let agents = self.agents.read(cx).state();
        let waiting = agents.list.iter().filter(|a| a.status == Status::Waiting);
        if waiting.count() >= 2 {
            return self.open_inbox(window, cx);
        }
        if let Some(id) = pick::waiting(&agents.list, agents.open.as_ref()) {
            self.chain_step(id, window, cx);
        }
    }

    fn open_inbox(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.agents.read(cx).state().list.clone();
        let view = cx.new(|cx| InboxView::new(&list, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, ev: &InboxEvent, window, cx| {
            this.close_overlay(window, cx);
            if let InboxEvent::Go(id) = ev {
                this.chain_step(id.clone(), window, cx);
            }
        });
        self.overlay = Some(Overlay::Inbox { view, _sub: sub });
        cx.notify();
    }

    /// `Alt-i`: the new-task sheet, the open agent's folder offered first.
    pub(super) fn open_new_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let agents = self.agents.read(cx).state();
        let open = agents.agent();
        let first: Vec<String> = open.map(|a| a.cwd.clone()).into_iter().collect();
        let view = cx.new(|cx| NewTaskView::new(first, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, ev: &NewTaskEvent, window, cx| {
            this.close_overlay(window, cx);
            if let NewTaskEvent::Launched(id) = ev {
                this.show_agent(id.clone(), window, cx);
            }
        });
        self.overlay = Some(Overlay::NewTask { view, _sub: sub });
        cx.notify();
    }

    /// A past session picked (`!`): resumed in a new window, opened once the server lists it.
    pub(super) fn resume_past(&mut self, past: Past, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let done = cx.background_spawn(async move { picker::past::resume(&past) });
            match done.await {
                Ok(Some(id)) => {
                    let _ = this.update_in(cx, |this, window, cx| this.show_agent(id, window, cx));
                }
                Ok(None) => {}
                Err(why) => eprintln!("valerie: resume: {why}"),
            }
        })
        .detach();
    }
}
