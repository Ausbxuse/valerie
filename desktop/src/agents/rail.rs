//! The previous-prompts rail in the thread's left margin (iter-864's view/rail.rs): an outline on
//! a thin track, the five of your prompts nearest the one in view, a header that expands the
//! rest; a click goes there; it hides with fewer than two prompts or no room beside the column.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{AnyElement, Context, FontWeight, MouseButton, SharedString, div, prelude::*, px};

use super::steps::Body;
use super::view::AgentsView;
use crate::shell::rail::Tip;
use crate::theme::{Theme, size};

/// Prompts the rail shows at rest (the current one centred while it can be).
const NEAR: usize = 5;

/// The rail's state: its header clicked open, and the thread's width as last laid out.
#[derive(Default)]
pub struct Rail {
    pub all: bool,
    pub pane_w: Rc<Cell<f32>>,
}

/// Whether a pane `pane_w` wide has margins for the rail beside a column `col_w` wide.
pub fn fits(pane_w: f32, col_w: f32) -> bool {
    pane_w >= col_w + 2.0 * size::PROMPT_RAIL_MARGIN()
}

/// The rail's header over rows `lo..=hi` of `n`: what's above and below them, or how to fold
/// the expanded list back.
pub fn head(lo: usize, hi: usize, n: usize, all: bool) -> String {
    if all {
        return "Show fewer".into();
    }
    let later = n.saturating_sub(hi + 1);
    let mut s = match lo {
        0 => "Prompts".to_owned(),
        _ => format!("{lo} earlier"),
    };
    if later > 0 {
        s += &format!(" \u{b7} {later} later");
    }
    s
}

/// How far the rail's list is scrolled to keep row `cur` of `n` centred in `shown` rows.
pub fn scroll(cur: usize, n: usize, shown: usize) -> usize {
    if n <= shown {
        return 0;
    }
    cur.saturating_sub(shown / 2).min(n - shown)
}

/// The prompt the view is on: the last one starting above the view's upper third (`starts`:
/// each prompt's top relative to the view's top, None when not laid out; `above`: whether it
/// lies above the view); the first while none has.
pub fn current(starts: &[(Option<f32>, bool)], vh: f32) -> usize {
    let on = |(t, above): &(Option<f32>, bool)| *above || t.is_some_and(|t| t <= vh / 3.0);
    starts.iter().rposition(on).unwrap_or(0)
}

impl AgentsView {
    /// Keeps the thread's width as laid out (the view's first child), drawing again when it
    /// changes so the rail shows or hides with the room.
    pub(super) fn rail_measure(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(Vec<gpui::Bounds<gpui::Pixels>>, &mut gpui::Window, &mut gpui::App) + 'static {
        let width = |b: &gpui::Bounds<gpui::Pixels>| f32::from(b.size.width);
        super::thread::measure(cx, self.rail.pane_w.clone(), width, |_, cx| cx.notify())
    }

    /// The rail, in the left margin; None with one prompt or no room.
    pub(super) fn rail_el(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let col_w = size::COLUMN_MAX() + 2.0 * size::COLUMN_GUTTER();
        let pane_w = self.rail.pane_w.get();
        let prompts = self.prompt_rows();
        let n = prompts.len();
        if n < 2 || !fits(pane_w, col_w) {
            return None;
        }
        let gutter = size::PROMPT_RAIL_GUTTER();
        let margin = (pane_w - col_w) / 2.0;
        let w = (margin - 2.0 * gutter).min(size::PROMPT_RAIL_W());
        let vh = f32::from(self.list.viewport_bounds().size.height).max(200.0);
        let cur = self.rail_current(&prompts, vh);
        let (_, cap_lh) = size::CAPTION();
        let row_h = size::PROMPT_RAIL_ROW();
        let room = vh - size::PROMPT_RAIL_TOP() - cap_lh - self.composer_h.get() - size::cp(40.0);
        let fit = ((room / row_h).floor() as usize).max(NEAR);
        let all = self.rail.all && n > NEAR;
        let shown = n.min(if all { fit } else { NEAR });
        let lo = scroll(cur, n, shown);
        let rows: Vec<_> = (lo..lo + shown)
            .map(|i| self.rail_row(i, prompts[i], i == cur, t, cx))
            .collect();
        let head = Self::rail_head(head(lo, lo + shown - 1, n, all), n, t, cx);
        let list = div().flex().flex_col().border_l_1().border_color(t.line);
        let el = div()
            .absolute()
            .top(px(size::PROMPT_RAIL_TOP()))
            .left(px(margin - gutter - w))
            .w(px(w))
            .text_size(px(size::PROMPT_RAIL_TEXT()))
            .line_height(px(row_h))
            .flex()
            .flex_col()
            .child(head)
            .child(list.children(rows));
        Some(el.into_any_element())
    }

    /// The prompt in view (`current`), from where the thread's rows lie in its viewport `vh` tall.
    fn rail_current(&self, prompts: &[usize], vh: f32) -> usize {
        let view = self.list.viewport_bounds();
        // following the end, the list measures no row: the last prompt is the current one
        let top = self.list.logical_scroll_top().item_ix;
        let starts: Vec<_> = prompts
            .iter()
            .map(|&ix| {
                let b = self.list.bounds_for_item(ix);
                (b.map(|b| f32::from(b.top() - view.top())), ix < top)
            })
            .collect();
        current(&starts, vh)
    }

    /// The rail's header, `label`; with more than `NEAR` of the `n` prompts a click expands or
    /// folds the list.
    fn rail_head(
        label: String,
        n: usize,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let (cap, cap_lh) = size::CAPTION();
        div()
            .id("agent-rail-head")
            .h(px(cap_lh))
            .mb(px(size::cp(8.0)))
            .ml(px(size::cp(12.0) + 1.0))
            .text_size(px(cap))
            .line_height(px(cap_lh))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t.text_3)
            .whitespace_nowrap()
            .child(label)
            .when(n > NEAR, |d| {
                d.cursor_pointer()
                    .hover(|d| d.text_color(t.text))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.rail.all = !v.rail.all;
                        cx.notify();
                    }))
            })
    }

    /// Prompt `i` (at thread row `ix`): its first line, the current one in the text colour
    /// with a segment on the track.
    fn rail_row(
        &self,
        i: usize,
        ix: usize,
        on: bool,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let text = match &self.rows[ix].body {
            Body::User(s) | Body::Unsent(s, _) => s.trim(),
            _ => "",
        };
        let line: SharedString = text.lines().next().unwrap_or("").to_owned().into();
        let tip: SharedString = text.to_owned().into();
        let seg = div()
            .absolute()
            .left(px(-1.0))
            .top(px(size::cp(6.0)))
            .bottom(px(size::cp(6.0)))
            .w(px(size::cp(2.0)))
            .rounded(px(size::cp(1.0)))
            .bg(t.text);
        div()
            .id(("agent-rail", i))
            .relative()
            .h(px(size::PROMPT_RAIL_ROW()))
            .pl(px(size::cp(12.0)))
            .pr(px(size::cp(16.0)))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_color(if on { t.text } else { t.text_3 })
            .when(on, |d| d.font_weight(FontWeight::MEDIUM).child(seg))
            .hover(|d| d.text_color(t.text))
            .child(
                div()
                    .min_w_0()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(line),
            )
            .tooltip(move |_, cx| cx.new(|_| Tip(tip.clone())).into())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |v, _, _, cx| {
                v.go_prompt(ix);
                cx.notify();
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rail_follows_the_view() {
        // (top in the view, above it): the last above the view's upper third is current
        let s = |v: &[(Option<f32>, bool)]| current(v, 900.0);
        assert_eq!(s(&[(Some(0.0), false), (Some(500.0), false)]), 0);
        assert_eq!(s(&[(None, true), (Some(200.0), false), (None, false)]), 1);
        assert_eq!(s(&[(None, true), (None, true), (Some(400.0), false)]), 1);
        assert_eq!(s(&[(Some(40.0), false), (None, false)]), 0);
        assert_eq!(s(&[]), 0);
        assert_eq!(scroll(5, 8, 5), 3);
        assert_eq!(head(3, 7, 8, false), "3 earlier");
        assert_eq!(head(0, 4, 8, false), "Prompts \u{b7} 3 later");
        assert_eq!(head(2, 6, 14, false), "2 earlier \u{b7} 7 later");
        assert_eq!(head(0, 7, 8, true), "Show fewer");
        assert_eq!(scroll(6, 8, 8), 0);
        let r = (scroll(0, 20, 9), scroll(10, 20, 9), scroll(19, 20, 9));
        assert_eq!(r, (0, 6, 11));
    }

    #[test]
    fn margins_hold_the_rail_or_hide_it() {
        let col = 640.0;
        assert!(fits(col + 2.0 * size::PROMPT_RAIL_MARGIN(), col));
        assert!(!fits(col + 2.0 * size::PROMPT_RAIL_MARGIN() - 1.0, col));
    }
}
