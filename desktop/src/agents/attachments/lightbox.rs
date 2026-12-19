//! A sent picture clicked open over the whole window: a dimmed backdrop, the picture centred,
//! fitted to the window less a margin and never past one image px per device px; Esc, q or a
//! click anywhere closes it, h / l (or the arrows) step through the conversation's pictures.
//! Also the fit every sent picture is drawn with (`natural_fit`).

use gpui::{
    AnyElement, App, MouseButton, ObjectFit, Pixels, Size, Window, anchored, deferred, div, img,
    point, prelude::*, px,
};

use super::remote::{Fetched, natural};
use crate::theme::Theme;
use crate::theme::size::cp;

/// The space the open picture keeps from the window's edges.
#[allow(non_snake_case)]
fn MARGIN() -> f32 {
    cp(32.0)
}
/// The open picture's corners (iter-864's inner radius).
#[allow(non_snake_case)]
fn RADIUS() -> f32 {
    cp(15.0)
}
/// The window ground's share in the backdrop under the dim.
const BACKDROP: f32 = 0.55;

/// A picture `px_w` x `px_h` image px drawn at one image px per device px (`scale` device px
/// per logical px), scaled down (aspect kept) to fit `max_w` x `max_h` logical px; never up.
/// Logical px, snapped to whole device px.
pub fn natural_fit(px_w: f32, px_h: f32, scale: f32, max_w: f32, max_h: f32) -> (f32, f32) {
    let scale = scale.max(0.01);
    if px_w <= 0.0 || px_h <= 0.0 {
        return (max_w.max(0.0), max_h.max(0.0));
    }
    let (w, h) = (px_w / scale, px_h / scale);
    let k = (max_w / w).min(max_h / h).clamp(0.0, 1.0);
    let snap = |v: f32| (v * scale).round().max(1.0) / scale;
    (snap(w * k), snap(h * k))
}

/// The picture `key` steps to from `at` among the conversation's `routes` (in order): h / left
/// the one before, l / right the one after, held at the ends; None for any other key.
pub fn step<'a>(routes: &'a [String], at: &str, key: &str) -> Option<&'a str> {
    let i = routes.iter().position(|r| r == at)?;
    let to = match key {
        "h" | "left" => i.saturating_sub(1),
        "l" | "right" => (i + 1).min(routes.len() - 1),
        _ => return None,
    };
    Some(&routes[to])
}

/// The picture at `route` open over a window of `vp`; `close` runs on a click.
pub fn lightbox(
    route: &str,
    vp: Size<Pixels>,
    scale: f32,
    t: &Theme,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let (vw, vh) = (f32::from(vp.width), f32::from(vp.height));
    let (w, h) = natural(route).map_or((vh / 2.0, vh / 2.0), |(nw, nh)| {
        natural_fit(
            nw as f32,
            nh as f32,
            scale,
            vw - 2.0 * MARGIN(),
            vh - 2.0 * MARGIN(),
        )
    });
    let route = route.to_owned();
    let picture = img(move |w: &mut Window, cx: &mut App| {
        w.use_asset::<Fetched>(&route, cx).flatten().map(Ok)
    })
    .w(px(w))
    .h(px(h))
    .object_fit(ObjectFit::Fill)
    .rounded(px(RADIUS()));
    // iter-864's image tile: a ring dark on light, light on dark.
    let ring = if t.dark {
        gpui::white().opacity(0.14)
    } else {
        gpui::black().opacity(0.12)
    };
    let tile = div()
        .flex_none()
        .rounded(px(RADIUS()))
        .border_1()
        .border_color(ring)
        .bg(t.bg_2)
        .child(picture);
    // iter-864's frosted backdrop (the window's ground at 55 %, a hairline) under the black dim.
    let dim = gpui::black().opacity(if t.dark { 0.45 } else { 0.30 });
    let veil = div()
        .size_full()
        .bg(dim)
        .flex()
        .items_center()
        .justify_center();
    let sheet = div()
        .id("agent-lightbox")
        .w(vp.width)
        .h(vp.height)
        .bg(t.backdrop.opacity(BACKDROP))
        .border_1()
        .border_color(t.text.opacity(if t.dark { 0.12 } else { 0.10 }))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, w, cx| {
            cx.stop_propagation();
            close(w, cx)
        })
        .child(veil.child(tile));
    let at = anchored().position(point(px(0.), px(0.))).child(sheet);
    deferred(at).with_priority(10).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{natural_fit, step};

    #[test]
    fn h_and_l_step_through_the_pictures_held_at_the_ends() {
        let r: Vec<String> = ["a", "b", "c"].map(String::from).into();
        assert_eq!(step(&r, "b", "h"), Some("a"));
        assert_eq!(step(&r, "b", "right"), Some("c"));
        assert_eq!(step(&r, "a", "left"), Some("a"));
        assert_eq!(step(&r, "c", "l"), Some("c"));
        assert_eq!(step(&r, "b", "j"), None);
        assert_eq!(step(&r, "x", "l"), None);
    }

    #[test]
    fn small_stays_natural_and_large_scales_down_keeping_aspect() {
        assert_eq!(natural_fit(236., 48., 2., 430., 220.), (118., 24.));
        assert_eq!(natural_fit(10., 10., 1., 1000., 1000.), (10., 10.));
        let (w, h) = natural_fit(2400., 1500., 2., 430., 220.);
        assert_eq!(h, 220.);
        assert!((w / h - 1.6).abs() < 0.02, "{w}x{h}");
        let (w, h) = natural_fit(3000., 100., 2., 430., 220.);
        assert_eq!(w, 430.);
        assert!((h - 430. / 30.).abs() < 0.6);
    }
}
