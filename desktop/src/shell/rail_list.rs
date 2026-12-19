//! The rail's tiles drawn: top to bottom, each at its place plus its glide (`rail_drag`); a
//! click shows its window, a press dragged up or down lifts the tile (`rail_dnd`), drawn over the
//! others under the pointer.

use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, ScrollHandle, SharedString, Stateful, WeakEntity,
    deferred, div, prelude::*, px,
};

use super::deskrail::{Tile, whole};
use super::rail::{Tip, dot};
use super::rail_dnd::{Ghost, RailDrag};
use super::rail_subs;
use super::view::Shell;
use crate::fonts;
use crate::theme::{Theme, size};

/// A tile on the rail: its window's place, what it shows, its dot, its offset from its place,
/// and whether it is the one held.
pub(super) struct Shown {
    pub i: usize,
    pub tile: Tile,
    pub mark: Option<Hsla>,
    pub dy: f32,
    pub held: bool,
}

pub(super) fn rail(
    tiles: Vec<Shown>,
    shell: WeakEntity<Shell>,
    scroll: &ScrollHandle,
    h: f32,
    theme: &Theme,
) -> Stateful<Div> {
    let tiles = tiles.into_iter().enumerate().map(|(slot, s)| {
        let (go, lift) = (shell.clone(), shell.clone());
        let el = tile(s.i, s.tile, s.mark, theme)
            .top(px(s.dy))
            .on_click(move |_, window, cx| {
                let _ = go.update(cx, |this, cx| this.go_desk(s.i, window, cx));
            })
            .on_drag(RailDrag, move |_, _, window, cx| {
                let y = f32::from(window.mouse_position().y);
                let _ = lift.update(cx, |this, cx| this.rail_lift(slot, y, cx));
                cx.new(|_| Ghost)
            });
        match s.held {
            true => deferred(el).with_priority(1).into_any_element(),
            false => el.into_any_element(),
        }
    });
    let tiles: Vec<AnyElement> = tiles.collect();
    let at = -f32::from(scroll.offset().y);
    let (moving, dropped) = (shell.clone(), shell);
    // the tiles' dots overhang the rail's right edge: its clip reaches that far (iter-864 paint_w)
    // more windows than fit scroll: the tiles keep their size
    div()
        .id("rail")
        .overflow_y_scroll()
        .track_scroll(scroll)
        .w(px(size::RAIL_W() + size::DOT_OVER()))
        .mr(px(-size::DOT_OVER()))
        .mt(px(size::SHEET_MARGIN() - size::TILE_GAP()))
        .h(px(h))
        .flex_none()
        .py(px(size::TILE_GAP()))
        .pl(px(size::TILE_X()))
        .on_drag_move::<RailDrag>(move |e, _, cx| {
            let y = f32::from(e.event.position.y);
            let _ = moving.update(cx, |this, cx| this.rail_move(y, cx));
        })
        .on_drop::<RailDrag>(move |_, window, cx: &mut App| {
            let _ = dropped.update(cx, |this, cx| this.rail_drop(window, cx));
        })
        .child(
            div()
                .relative()
                .top(px(at - whole(at)))
                .flex()
                .flex_col()
                .gap(px(size::TILE_GAP()))
                .children(tiles),
        )
}

fn tile(i: usize, t: Tile, mark: Option<Hsla>, theme: &Theme) -> Stateful<Div> {
    // opaque in glass mode too: the tint laid on the solid backdrop (the user's call)
    let solid = |a| theme.backdrop.blend(theme.bar_fg.opacity(a));
    let (fill, ink) = if t.current {
        (theme.bar_fg, theme.bar_frame)
    } else {
        (solid(size::TILE_FILL), theme.bar_muted)
    };
    let hover = solid(size::TILE_FILL_HOVER);
    // iter-864: on the inverted tile the focused pip is the frame's colour, the others a mid
    // grey; another tile's pips the quiet text colour
    let pips = (0..t.pips).map(|i| {
        let c = match (t.current, t.bright == Some(i)) {
            (true, true) => theme.bar_frame,
            (true, false) => gpui::hsla(240.0 / 360.0, 0.03, 0.51, 0.7),
            _ => theme.text_3,
        };
        div()
            .w(px(size::PIP_W()))
            .h(px(size::PIP_H()))
            .rounded(px(size::PIP_H() / 2.0))
            .bg(c)
    });
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let now = now.map_or(0, |d| d.as_millis() as u64);
    let name: SharedString = match &t.subs {
        Some(subs) => format!("{}\n{}", t.name, rail_subs::words(subs, now)).into(),
        None => t.name.clone().into(),
    };
    let bar = (t.subs.as_ref()).map(|subs| rail_subs::bar(subs, t.pips, t.current, theme));
    div()
        .id(SharedString::from(format!("desk {i}")))
        .relative()
        .flex_none()
        .size(px(size::TILE()))
        .rounded(px(size::TILE_RADIUS()))
        .bg(fill)
        .when(!t.current, |d| d.hover(|d| d.bg(hover)))
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(size::MONO_GAP()))
        .font_family(fonts::SANS)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(size::TILE_FONT()))
        .line_height(px(size::TILE_FONT()))
        .text_color(ink)
        .child(t.mono)
        .when(t.pips > 0, |d| {
            d.child(div().flex().gap(px(size::PIP_GAP())).children(pips))
        })
        .children(bar)
        .children(mark.map(|c| dot(c, theme)))
        .tooltip(move |_, cx| cx.new(|_| Tip(name.clone())).into())
}
