//! The conversation's keys carried out on `AgentsView`: scrolling and following the bottom,
//! opening steps, giving the composer the keyboard, and the requests that stop a turn or
//! answer a question.

use std::rc::Rc;
use std::time::{Instant, SystemTime};

use gpui::{App, Context, FollowMode, KeyDownEvent, Window};

use super::attachments::lightbox::step;
use super::attachments::remote::route;
use super::keys::{Act, Mode, SCREEN_OVERLAP};
use super::rows::{self, Ctx};
use super::scroll::{self, from_bottom};
use super::steps::Body;
use super::view::AgentsView;
use crate::review::view::{Requested, Turn};
use crate::theme::Theme;

/// `Space f a`: the shell opens the agents picker.
pub struct PickAgents;

impl gpui::EventEmitter<PickAgents> for AgentsView {}

/// `:` or a leader map not the conversation's: keys for nvim, in its notation.
pub struct ToNvim(pub String);

impl gpui::EventEmitter<ToNvim> for AgentsView {}

impl AgentsView {
    pub(super) fn on_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(at) = self.lightbox.as_deref() {
            let key = ev.keystroke.key.as_str();
            let routes = self.pictures();
            if matches!(key, "escape" | "q") {
                self.lightbox = None;
            } else if let Some(to) = step(&routes, at, key) {
                self.lightbox = Some(to.to_owned());
            }
            cx.notify();
            cx.stop_propagation();
            return;
        }
        let composer = self.composer.read(cx).focus_handle();
        let m = &ev.keystroke.modifiers;
        if composer.is_focused(window) || m.alt || m.platform {
            return;
        }
        let key = ev.keystroke.key.as_str();
        let named = matches!(
            key,
            "escape" | "enter" | "up" | "down" | "pageup" | "pagedown" | "home" | "end"
        );
        let key = match ev.keystroke.key_char.as_deref() {
            Some(ch) if !named && !m.control && !ch.is_empty() => ch,
            _ => key,
        };
        let mode = Mode {
            asking: self.state.ask.is_some(),
            working: self.state.busy(),
        };
        let to_tray = !m.control && !self.keys.leading();
        if to_tray && self.composer.update(cx, |c, cx| c.tray_key(key, cx)) {
            return cx.stop_propagation();
        }
        if !self.keys.leading() && self.select_key(key, m.control, window, cx) {
            return cx.stop_propagation();
        }
        let act = self.keys.key(key, m.control, mode, Instant::now());
        if act != Act::None {
            cx.stop_propagation();
        }
        self.act(act, window, cx);
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        let page = f32::from(self.list.viewport_bounds().size.height);
        match act {
            Act::None => {}
            Act::Armed if self.state.busy() => self.say("Esc again stops the turn"),
            Act::Armed => {}
            Act::Scroll(by) => self.glide_by(by),
            Act::Page(share) => self.glide_by(page * share),
            Act::Screen(dir) => self.glide_by((page - SCREEN_OVERLAP) * dir),
            Act::Top => self.glide_end(false),
            Act::Bottom => self.glide_end(true),
            Act::Compose => self.composer.update(cx, |c, cx| c.compose(window, cx)),
            Act::Enter => self.composer.update(cx, |c, cx| c.enter(window, cx)),
            Act::Put(after) => self.composer.update(cx, |c, cx| c.paste_vim(after, cx)),
            Act::ClearCards => {
                if self.composer.update(cx, |c, cx| c.clear_cards(cx)) {
                    self.say("context cleared");
                }
            }
            Act::Toggle => {
                let key = self.hovered.clone().or_else(|| self.last_expandable());
                if let Some(key) = key {
                    self.toggle(&key, cx);
                }
            }
            Act::OpenAll => self.open_all(),
            Act::Density => self.toggle_density(cx),
            Act::Shells => self.toggle(super::steps::SHELLS, cx),
            Act::CloseAll => {
                self.opened.clear();
                self.redraw_all();
            }
            Act::Stop => self.request(self.state.interrupt(), cx),
            Act::Choose(key) => self.request(self.state.answer(Some(&key)), cx),
            Act::Move(by) => {
                self.state.ask_move(by);
                self.refresh();
            }
            Act::Answer => self.request(self.state.answer(None), cx),
            Act::Tray(open) => self.composer.update(cx, |c, cx| c.set_tray_open(open, cx)),
            Act::Edit => self.start_edit(window, cx),
            Act::Agents => cx.emit(PickAgents),
            Act::Command => cx.emit(ToNvim(":".into())),
            Act::Leader(keys) => cx.emit(ToNvim(keys)),
            Act::Prompt(next) => {
                self.step_prompt(next);
            }
            Act::Review if self.state.ended.is_some() => self.resume_ended(cx),
            Act::Review => {
                let files = crate::review::model::last_turn(&self.state.messages);
                match self.state.open.clone() {
                    Some(id) if !files.is_empty() => {
                        let thread = cx.weak_entity();
                        cx.emit(Requested(Turn { files, thread }, id));
                    }
                    _ => self.say("no edits in its last turn to review"),
                }
            }
        }
        cx.notify();
    }

    /// Opens every expandable step and group (zO's whole-thread form).
    fn open_all(&mut self) {
        let keys = self.rows.iter().flat_map(|r| match &r.body {
            Body::Group { steps, .. } => {
                let inner = steps.iter().filter(|s| s.expandable());
                let mut keys: Vec<String> = inner.map(|s| s.key.clone()).collect();
                keys.push(r.key.clone());
                keys
            }
            Body::Step(s) if s.expandable() => vec![s.key.clone()],
            _ => Vec::new(),
        });
        self.opened.extend(keys.collect::<Vec<_>>());
        self.redraw_all();
    }

    /// Scrolls the thread by `by` px (down is positive), following again at its end.
    pub(super) fn scroll(&mut self, by: f32) {
        scroll::scroll_by(&self.list, by);
        self.scrolled();
    }

    /// After a scroll: follows again within 8 px of the bottom; true when that changed. The
    /// list sticks to its end again only once there, so a few px up from it stay up.
    pub(super) fn scrolled(&mut self) -> bool {
        self.place.back_to = None;
        let gap = from_bottom(&self.list);
        let changed = self.follow.scrolled(gap);
        if gap < 1.0 && !self.list.is_following_tail() {
            self.list.set_follow_mode(FollowMode::Tail);
        }
        changed
    }

    /// The bottom, following new rows again.
    pub(super) fn jump_bottom(&mut self) {
        self.list.set_follow_mode(FollowMode::Tail);
        self.follow.0 = true;
    }

    /// Every row's height may have changed: measure them again.
    pub(super) fn redraw_all(&mut self) {
        self.list.remeasure();
    }

    fn last_expandable(&self) -> Option<String> {
        self.rows.iter().rev().find_map(|r| match &r.body {
            Body::Group { .. } => Some(r.key.clone()),
            Body::Step(s) if s.expandable() => Some(s.key.clone()),
            _ => None,
        })
    }

    /// Tells the composer whether the open agent works (`Agents::busy`): its stop button then.
    pub(super) fn sync_busy(&mut self, cx: &mut Context<Self>) {
        let busy = self.state.busy() || self.state.starting(SystemTime::now());
        self.composer.update(cx, |c, cx| c.set_working(busy, cx));
    }

    /// What the rows draw with, their handlers calling back into this view.
    pub(super) fn row_ctx<'a>(&'a self, theme: &'a Theme, cx: &mut Context<Self>) -> Ctx<'a> {
        Ctx {
            open: &self.opened,
            reveal: Some(&self.reveal),
            theme,
            copied: &self.copied,
            agent: self.state.open.as_ref(),
            cwd: self.state.agent().map(|a| a.cwd.as_str()),
            ask_at: self.state.ask_at,
            busy: super::tail::works(&self.state),
            scale: self.scale,
            on_picture: self.on_key_of(cx, |this, route, cx| {
                this.lightbox = Some(route.to_owned());
                cx.notify();
            }),
            on_toggle: self.on_key_of(cx, |this, key, cx| this.toggle(key, cx)),
            on_answer: self.on_key_of(cx, |this, key, cx| {
                this.request(this.state.answer(Some(key)), cx)
            }),
            on_hover: {
                let this = cx.entity().downgrade();
                Rc::new(move |key: &str, on: bool, _: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, _| match on {
                        true => this.hovered = Some(key.to_owned()),
                        false if this.hovered.as_deref() == Some(key) => this.hovered = None,
                        false => {}
                    });
                })
            },
            on_redo: (!self.state.awaiting)
                .then(|| self.on_key_of(cx, |this, ask, cx| this.redo(ask, cx))),
            on_edit: (!self.state.awaiting && self.state.agent().is_some()).then(|| {
                let this = cx.entity().downgrade();
                Rc::new(move |key: &str, window: &mut Window, cx: &mut App| {
                    let _ = this.update(cx, |this, cx| this.start_edit_at(Some(key), window, cx));
                }) as rows::OnKey
            }),
        }
    }

    /// The routes of every picture the conversation carries (sent ones and the replies'), top
    /// to bottom: what the lightbox's h / l step through.
    fn pictures(&self) -> Vec<String> {
        let Some(id) = self.state.open.as_ref() else {
            return Vec::new();
        };
        let media = super::prose_el::Media {
            dir: self.state.agent().map(|a| a.cwd.clone().into()),
            host: Some(id.host.clone()),
            open: None,
        };
        let row = |body: &Body| match body {
            Body::User(t) | Body::Unsent(t, _) => {
                let sent = valerie_proto::images::attached_images(t).1;
                sent.iter().map(|p| route(id, p)).collect()
            }
            Body::Reply(t) => (super::prose::blocks(t).into_iter())
                .filter_map(|b| match b {
                    super::prose::Block::Image(p) => super::prose_el::picture_key(&p, &media),
                    _ => None,
                })
                .map(|(key, ..)| key)
                .collect(),
            _ => Vec::new(),
        };
        self.rows.iter().flat_map(|r| row(&r.body)).collect()
    }

    /// A row handler that runs `f` on this view with the row's (or choice's) key.
    fn on_key_of(
        &self,
        cx: &mut Context<Self>,
        f: fn(&mut Self, &str, &mut Context<Self>),
    ) -> rows::OnKey {
        let this = cx.entity().downgrade();
        Rc::new(move |key: &str, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| f(this, key, cx));
        })
    }
}
