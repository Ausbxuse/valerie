//! How the thread scrolls in the view: the list (top-aligned, following its end) told of the touchpad's moves, and key scrolls and mouse-wheel notches glided a frame at a time (the end a glide reaches follows new rows again).

use std::time::Instant;

use gpui::{
    Context, DispatchPhase, Div, FollowMode, Hitbox, HitboxBehavior, IntoElement, ListAlignment,
    ListOffset, ListState, ParentElement, ScrollDelta, ScrollWheelEvent, Styled, Window, canvas,
    div, px,
};

use super::glide::{Known, MEASURED};
use super::scroll::{set_top, top_and_max};
use super::view::AgentsView;

impl AgentsView {
    /// The thread's list, at its end and following it; a scroll of it is measured once gpui
    /// lets go of the list (it calls the handler with the list still borrowed).
    pub(super) fn thread_list(cx: &mut Context<Self>) -> ListState {
        // only the rows near the view are measured: a thread of long replies, measured whole,
        // froze the window for a second when it opened
        let list = ListState::new(0, ListAlignment::Top, px(MEASURED));
        list.set_follow_mode(FollowMode::Tail);
        let this = cx.entity().downgrade();
        list.set_scroll_handler(move |_, _, cx| {
            // the list notifies the view next: only the rows' place changed
            crate::still::only_moved();
            let this = this.clone();
            cx.defer(move |cx| {
                let _ = this.update(cx, |this, cx| {
                    if this.scrolled() {
                        cx.notify();
                    }
                });
            });
        });
        list
    }

    fn known(&self) -> Known {
        let (top, max) = top_and_max(&self.list);
        Known { top, max }
    }

    /// Glides the thread `by` px (down is positive) from where the last glide heads.
    pub(super) fn glide_by(&mut self, by: f32) {
        self.glide.by(self.known(), by, Instant::now());
        self.glide.at = self.top_row();
    }

    /// The thread with a hook over it, ahead of the list's own: a mouse wheel's notch glides
    /// there as a key scroll does (iter-864's scroll.rs), and one mid-glide moves the target on.
    /// A notch over what covers the thread (the open tray's sheet) is that one's.
    pub(super) fn wheel_glide(&self, thread: impl IntoElement, cx: &mut Context<Self>) -> Div {
        let me = cx.weak_entity();
        let place = |bounds, window: &mut Window, _: &mut gpui::App| {
            window.insert_hitbox(bounds, HitboxBehavior::Normal)
        };
        let hook = move |_, hitbox: Hitbox, window: &mut Window, _: &mut gpui::App| {
            window.on_mouse_event(move |ev: &ScrollWheelEvent, phase, window, cx| {
                let notch = matches!(ev.delta, ScrollDelta::Lines(_));
                let under = hitbox.should_handle_scroll(window);
                if phase != DispatchPhase::Capture || !notch || !under {
                    return;
                }
                let dy = f32::from(ev.delta.pixel_delta(window.line_height()).y);
                if dy == 0.0 || ev.modifiers.control || ev.modifiers.alt {
                    return;
                }
                cx.stop_propagation();
                let _ = me.update(cx, |this, cx| {
                    this.glide_by(-dy);
                    crate::still::only_moved();
                    cx.notify();
                });
            });
        };
        let hook = canvas(place, hook).absolute().top_0().left_0();
        div()
            .size_full()
            .relative()
            .child(thread)
            .child(hook.size_full())
    }

    /// The row at the view's top and how far into it.
    fn top_row(&self) -> (usize, f32) {
        let top = self.list.logical_scroll_top();
        (top.item_ix, f32::from(top.offset_in_item))
    }

    /// A key scroll is on its way.
    pub fn gliding(&self) -> bool {
        self.glide.moving()
    }

    /// Glides to the thread's top (`false`) or its end (`true`); from further off than is
    /// measured, only the last of the way up, and the end is a cut.
    pub(super) fn glide_end(&mut self, bottom: bool) {
        let known = self.known();
        if bottom && known.max - known.top >= MEASURED {
            return self.jump_bottom();
        }
        if !bottom && known.top >= MEASURED {
            self.glide = Default::default();
            self.glide.jumped = true;
            let near = px(MEASURED / 2.0);
            self.list.scroll_to(ListOffset {
                item_ix: 0,
                offset_in_item: near,
            });
        }
        let y = if bottom { known.max } else { 0.0 };
        self.glide.to(self.known(), y, Instant::now());
        self.glide.at = self.top_row();
    }

    /// One frame of the glide: the list's top set where the spring is, the next frame asked
    /// for while it moves; at its end the thread follows again when that is the bottom.
    pub(super) fn glide_frame(&mut self, window: &mut Window) {
        if std::mem::take(&mut self.glide.jumped) {
            return crate::asks::frame(window, "scroll:jumped");
        }
        if !self.glide.moving() {
            return;
        }
        let (ix, into) = self.top_row();
        let same = ix == self.glide.at.0 && (into - self.glide.at.1).abs() < 1.0;
        let bottom = self.glide.ends_at_bottom();
        let Some(y) = self.glide.frame(self.known(), same, Instant::now()) else {
            return;
        };
        set_top(&self.list, y);
        self.glide.at = self.top_row();
        if self.glide.moving() {
            self.scrolled();
            crate::still::only_moved();
            crate::asks::frame(window, "scroll:glide");
        } else if bottom {
            self.jump_bottom();
        } else {
            self.scrolled();
        }
    }

    /// Scrolls row `ix` into view, from any distance.
    pub(super) fn reveal_row(&self, ix: usize) {
        let below = ix > self.list.logical_scroll_top().item_ix;
        if below && self.list.bounds_for_item(ix).is_none() {
            // not measured yet: from the view's top (the list fills a last screen itself)
            let offset_in_item = px(0.0);
            let item_ix = ix;
            return self.list.scroll_to(ListOffset {
                item_ix,
                offset_in_item,
            });
        }
        self.list.scroll_to_reveal_item(ix);
    }
}
