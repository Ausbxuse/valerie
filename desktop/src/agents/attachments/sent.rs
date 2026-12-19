//! The pictures a message carries, drawn right-aligned above its bubble (ChatGPT's way): one
//! stands at most 220 tall, several 132; each at its natural size (one image px per device px),
//! only scaled down, never cropped; a click opens it in the lightbox.

use gpui::{AnyElement, App, ObjectFit, Window, div, img, prelude::*, px, relative};
use valerie_proto::AgentId;

use super::lightbox::natural_fit;
use super::remote::{Fetched, natural, route};
use crate::agents::rows::OnKey;
use crate::theme::Theme;
use crate::theme::size::{BUBBLE_SHARE, COLUMN_MAX, cp};

/// The rows' height: one picture alone, or each of several.
pub fn height(n: usize) -> f32 {
    if n <= 1 { cp(220.0) } else { cp(132.0) }
}

/// The pictures at `paths` (on agent `id`'s machine) above a bubble, drawn for `scale` device
/// px per logical px; a click hands `open` the picture's route.
pub fn pictures(
    id: &AgentId,
    paths: &[String],
    key: &str,
    scale: f32,
    open: &OnKey,
    t: &Theme,
) -> AnyElement {
    let h = height(paths.len());
    let max_w = COLUMN_MAX() * BUBBLE_SHARE;
    let cells = paths.iter().enumerate().map(|(i, path)| {
        let route = route(id, path);
        let (w, ph) = natural(&route).map_or((h - 2.0, h - 2.0), |(nw, nh)| {
            natural_fit(nw as f32, nh as f32, scale, max_w - 2.0, h - 2.0)
        });
        let (w, ph) = (w.max(2.0), ph.max(2.0));
        let radius = cp(10.0).min((w + 2.0) / 2.0).min((ph + 2.0) / 2.0);
        let open = open.clone();
        let at = route.clone();
        let picture = img(move |w: &mut Window, cx: &mut App| {
            w.use_asset::<Fetched>(&route, cx).flatten().map(Ok)
        })
        .w(px(w))
        .h(px(ph))
        .flex_none()
        .object_fit(ObjectFit::Fill)
        .rounded(px((radius - 1.0).max(0.0)));
        div()
            .id(gpui::SharedString::from(format!("sent-img-{key}-{i}")))
            .flex_none()
            .w(px(w + 2.0))
            .h(px(ph + 2.0))
            .overflow_hidden()
            .rounded(px(radius))
            .border_1()
            .border_color(t.line)
            .bg(t.bg_2)
            .cursor_pointer()
            .on_click(move |_, window, cx| open(&at, window, cx))
            .child(picture)
    });
    div()
        .max_w(relative(BUBBLE_SHARE))
        .mb(px(cp(8.0)))
        .flex()
        .flex_wrap()
        .justify_end()
        .gap(px(cp(8.0)))
        .children(cells)
        .into_any_element()
}
