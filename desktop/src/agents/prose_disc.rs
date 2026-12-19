//! A task's disc in prose (iter-864's md/task.rs, as the phone draws it): open, a thin round
//! outline in the muted text colour; done, filled with the accent and a check in the page colour.

use gpui::{AnyElement, Bounds, MouseButton, Pixels, Window, canvas, div, point, prelude::*, px};

use crate::status::ring::{arc, disc as fill, stroke};
use crate::theme::Theme;

/// The outline's and the check's stroke width.
const EDGE: f32 = 1.4;
/// The check's three points, as fractions of the disc's side.
const TICK: [(f32, f32); 3] = [(0.29, 0.53), (0.44, 0.67), (0.72, 0.36)];

/// A task's disc was clicked: the task in block `0` (a note's view toggles it).
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = valerie, no_json)]
pub struct TaskClicked(pub usize);

/// A task's disc, `side` across (1 em), centred in a row `line` tall. With `click` (a note's
/// task block) a press dispatches `TaskClicked` (the caret it brings shows the line's source, so
/// a release would find no disc); without (a reply's) it is plain, no hitbox.
pub fn disc(done: bool, click: Option<usize>, side: f32, line: f32, theme: &Theme) -> AnyElement {
    let side = side.round();
    let (muted, accent, page) = (theme.text_3, theme.accent, theme.page);
    let paint = move |b: Bounds<Pixels>, _: (), window: &mut Window, _: &mut gpui::App| {
        let o = b.origin;
        let r = side / 2.0;
        let c = point(o.x + px(r), o.y + px(r));
        if done {
            fill(window, c, r, accent);
            let tick: Vec<_> = TICK
                .iter()
                .map(|(u, v)| point(o.x + px(u * side), o.y + px(v * side)))
                .collect();
            stroke(window, &tick, EDGE, false, page);
        } else {
            arc(window, c, r - EDGE / 2.0, EDGE, 1.0, muted, false);
        }
    };
    let row = div()
        .h(px(line))
        .flex()
        .items_center()
        .child(canvas(|_, _, _| {}, paint).size(px(side)).flex_none());
    match click {
        Some(block) => row
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                window.dispatch_action(Box::new(TaskClicked(block)), cx);
            })
            .into_any_element(),
        None => row.into_any_element(),
    }
}
