//! Where the thread is scrolled: it follows new rows while within 8 px of the bottom, and
//! scrolled up shows the round ↓ button above the composer.
//!
//! API: `Follow` (the rule, no gpui), `from_bottom(&ListState)`, `scroll_by(&ListState, px)`,
//! `top_and_max`, `set_top`, `to_bottom(theme, on_click)`.

use gpui::{App, ClickEvent, IntoElement, ListState, Window, div, point, prelude::*, px};

use crate::icons::icon;
use crate::theme::size::{
    COMPOSER_GAP_BELOW, COMPOSER_H, COMPOSER_TOP, THREAD_TOP, TO_BOTTOM, TO_BOTTOM_ABOVE,
    TO_BOTTOM_ICON,
};
use crate::theme::{Theme, shadows};

/// Within this many px of the bottom counts as at it.
pub const SLACK: f32 = 8.0;

/// Whether the thread sticks to its bottom as rows come in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Follow(pub bool);

impl Default for Follow {
    fn default() -> Self {
        Follow(true)
    }
}

impl Follow {
    /// After a scroll the thread is `gap` px above its bottom; true when following changed.
    pub fn scrolled(&mut self, gap: f32) -> bool {
        let follow = gap <= SLACK;
        std::mem::replace(&mut self.0, follow) != follow
    }
}

/// The farthest the thread scrolls: its rows and the top padding over the view's height.
fn max_top(list: &ListState) -> f32 {
    f32::from(list.max_offset_for_scrollbar().y) + THREAD_TOP()
}

/// How far the view's top is below the thread's top, in px. At its end the list keeps no top
/// of its own (gpui's bottom-aligned list measures from the end), which is the farthest.
fn top(list: &ListState) -> f32 {
    let at_end = list.logical_scroll_top().item_ix >= list.item_count();
    match at_end {
        true => max_top(list),
        false => -f32::from(list.scroll_px_offset_for_scrollbar().y),
    }
}

/// How far the list's view is above its bottom, in px.
pub fn from_bottom(list: &ListState) -> f32 {
    (max_top(list) - top(list)).max(0.0)
}

/// Scrolls by `by` px (down is positive) from where the view is drawn, also from the end
/// (gpui's own `scroll_by` counts from the end's logical top there, and the list snaps back).
pub fn scroll_by(list: &ListState, by: f32) {
    set_top(list, top(list) + by);
}

/// Where the view's top is and the farthest it goes, in px down from the thread's top.
pub fn top_and_max(list: &ListState) -> (f32, f32) {
    (top(list), max_top(list).max(0.0))
}

/// Puts the view's top `y` px down the thread (clamped to its rows).
pub fn set_top(list: &ListState, y: f32) {
    let to = y.clamp(0.0, max_top(list).max(0.0));
    list.set_offset_from_scrollbar(point(px(0.), px(to)));
}

/// The round ↓ over the thread's foot, centred, just above the composer.
pub fn to_bottom(
    theme: &Theme,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let above = COMPOSER_TOP() + COMPOSER_H() + COMPOSER_GAP_BELOW() + TO_BOTTOM_ABOVE();
    let disc = div()
        .size_full()
        .rounded_full()
        .bg(theme.to_bottom_bg)
        .flex()
        .items_center()
        .justify_center()
        .child(
            icon("arrow-down")
                .size(px(TO_BOTTOM_ICON()))
                .text_color(theme.text),
        );
    // the ring is a disc under a 1 px smaller one: a round border darkens where its halves meet
    let button = div()
        .id("to-bottom")
        .size(px(TO_BOTTOM()))
        .rounded_full()
        .p(px(1.0))
        .bg(theme.to_bottom_ring)
        .shadow(shadows(&theme.to_bottom_shadow))
        .cursor_pointer()
        .child(disc)
        .on_click(on_click);
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom(px(above))
        .flex()
        .justify_center()
        .child(button)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_within_eight_px_of_the_bottom() {
        let mut f = Follow::default();
        let table = [
            (0.0, false, true),
            (8.0, false, true),
            (8.5, true, false),
            (300.0, false, false),
            (2.0, true, true),
        ];
        for (gap, changed, follow) in table {
            assert_eq!(f.scrolled(gap), changed, "{gap}");
            assert_eq!(f.0, follow, "{gap}");
        }
    }
}
