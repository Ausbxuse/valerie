//! The corner's tooltips (iter-864's status card and hover note): a [`Card`] drawn as one card
//! (the title with its key number dim, a graph or meter, label / value rows on a two-column grid,
//! labels dim and values mono right-aligned, hairlines between sections; the theme's raised
//! ground, a soft shadow), or a one-line note in the app's shared `Tip`. Both hang above the
//! pointer from where they opened and stay there while shown, kept inside the window.

use std::cell::RefCell;
use std::collections::HashMap;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, AnyView, App, Corner, Div, Entity, FontFeatures, FontWeight, Hsla, Pixels, Point,
    SharedString, Window, anchored, div, point, prelude::*, px, relative,
};

use super::card_graph;
use super::cards::{Block, Card};
use crate::fonts;
use crate::shell::rail::Tip;
use crate::theme::{Shadow, Theme, hex, shadows, size};

/// How a card is built from the corner's readings.
type Make = Rc<dyn Fn() -> Card>;

thread_local! {
    /// The latest way to build each card, by where in the code it is made: the corner's every
    /// redraw puts its new readings here, and an open card draws from them.
    static LATEST: RefCell<HashMap<&'static Location<'static>, Make>> = RefCell::default();
}

/// How often an open card draws its readings again.
const LIVE: Duration = Duration::from_secs(1);

/// What `.tooltip()` takes: the card `make` builds, kept up to date while it is open (it draws
/// from the corner's latest readings each second).
#[track_caller]
pub fn tip(make: impl Fn() -> Card + 'static) -> impl Fn(&mut Window, &mut App) -> AnyView {
    let at = Location::caller();
    LATEST.with_borrow_mut(|m| m.insert(at, Rc::new(make)));
    move |_, cx| {
        let tip = cx.new(|_| CardTip(at, None));
        let weak = tip.downgrade();
        cx.spawn(async move |cx| {
            loop {
                cx.background_executor().timer(LIVE).await;
                if weak.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        tip.into()
    }
}

/// The card made at `at`, from its latest readings.
fn latest(at: &'static Location<'static>) -> Card {
    LATEST
        .with_borrow(|m| m.get(at).map(|make| make()))
        .unwrap_or_default()
}

/// What `.tooltip()` takes: the app's note saying `text`, hung like the cards.
pub fn note(text: String) -> impl Fn(&mut Window, &mut App) -> AnyView {
    move |_, cx| {
        let tip = cx.new(|_| Tip(SharedString::from(text.clone())));
        cx.new(|_| Note(tip, None)).into()
    }
}

/// A length of iter-864's, in whole px at the UI scale.
fn sp(css: f32) -> f32 {
    size::cp(css).round()
}

/// `child` hung by its bottom-left corner `offset` up and left of where the pointer was when it
/// first drew (iter-864's tipfixed: neither the pointer moving nor the content changing moves it).
fn hang(
    spot: &mut Option<Point<Pixels>>,
    w: &Window,
    offset: (f32, f32),
    child: impl IntoElement,
) -> Div {
    let m = w.mouse_position();
    let at = *spot.get_or_insert(point(m.x - px(offset.0), m.y - px(offset.1)));
    div().size_0().child(
        anchored()
            .position(at)
            .anchor(Corner::BottomLeft)
            .snap_to_window_with_margin(px(sp(4.0)))
            .child(child),
    )
}

struct Note(Entity<Tip>, Option<Point<Pixels>>);

impl Render for Note {
    fn render(&mut self, window: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        // iter-864's note: half a ui line plus a gap above the pointer, a gap left of it
        hang(
            &mut self.1,
            window,
            (sp(8.0), sp(10.0) + sp(8.0)),
            self.0.clone(),
        )
    }
}

struct CardTip(&'static Location<'static>, Option<Point<Pixels>>);

fn tnum() -> FontFeatures {
    FontFeatures(Arc::new(vec![("tnum".into(), 1)]))
}

/// Label / value rows: labels in `label`, values mono in the text colour, right-aligned.
fn grid(rows: &[(String, String)], label: Hsla, text: f32, t: &Theme) -> Div {
    let col = || div().flex().flex_col().gap(px(size::CARD_ROW_GAP()));
    let labels = rows.iter().map(|r| div().child(r.0.clone()));
    let values = rows.iter().map(|r| div().child(r.1.clone()));
    div()
        .flex()
        .gap(px(size::CARD_GAP()))
        .text_size(px(text))
        .child(col().text_color(label).children(labels))
        .child(
            col()
                .flex_1()
                .items_end()
                .font_family(fonts::MONO)
                .text_color(t.text)
                .children(values),
        )
}

/// A meter `frac` full in `fill` on the status edge's track.
fn meter(frac: f32, fill: Hsla, t: &Theme) -> Div {
    let (h, r) = (px(size::CARD_METER()), px(size::CARD_METER() / 2.0));
    let bar = div()
        .h_full()
        .w(relative(frac.clamp(0.0, 1.0)))
        .rounded(r)
        .bg(fill);
    div().w_full().h(h).rounded(r).bg(t.edge).child(bar)
}

fn block(b: &Block, t: &Theme) -> AnyElement {
    match b {
        Block::Graph(busy, sys) => {
            let g = card_graph::graph(busy.clone(), sys.clone(), (t.blue, t.purple, t.edge));
            div()
                .w_full()
                .h(px(size::CARD_GRAPH_H()))
                .child(g)
                .into_any_element()
        }
        Block::Meter(f) => meter(*f, t.bar_muted, t).into_any_element(),
        Block::Rows(rows) => grid(rows, t.text_3, size::CARD_TEXT().0, t).into_any_element(),
        Block::Procs(rows) => grid(rows, t.text_2, size::CARD_SMALL(), t).into_any_element(),
        Block::Usage { label, value, frac } => {
            let head = div()
                .flex()
                .justify_between()
                .gap(px(size::CARD_GAP()))
                .text_size(px(size::CARD_SMALL()))
                .child(div().child(label.clone()))
                .child(
                    div()
                        .font_family(fonts::MONO)
                        .text_color(t.text_3)
                        .child(value.clone()),
                );
            div()
                .flex()
                .flex_col()
                .gap(px(size::CARD_ROW_GAP()))
                .child(head)
                .child(meter(*frac, t.blue, t))
                .into_any_element()
        }
        // a hairline across the card's padding
        Block::Sep => div()
            .h(px(1.0))
            .mx(px(-size::CARD_PAD().0))
            .my(px(size::CARD_SECTION()))
            .bg(t.line)
            .into_any_element(),
    }
}

impl Render for CardTip {
    fn render(&mut self, window: &mut Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let t = Theme::current(window);
        let c = latest(self.0);
        let (pad_x, pad_y) = size::CARD_PAD();
        let sec = size::CARD_SECTION();
        // each section after the first in its group a section's gap below the last
        let mut first = true;
        let body: Vec<AnyElement> = (c.blocks.iter())
            .map(|b| {
                let top = if first || *b == Block::Sep { 0.0 } else { sec };
                first = *b == Block::Sep;
                div().mt(px(top)).child(block(b, &t)).into_any_element()
            })
            .collect();
        let head = div()
            .flex()
            .justify_between()
            .gap(px(size::CARD_GAP()))
            .when(!body.is_empty(), |d| d.mb(px(sec)))
            .child(div().font_weight(FontWeight::MEDIUM).child(c.title.clone()))
            .child(
                div()
                    .text_color(t.text_3)
                    .font_features(tnum())
                    .child(c.key.clone()),
            );
        let (text, line) = size::CARD_TEXT();
        // iter-864's popover card shadow: 4 down, 16 blurred, black at 12 %
        let drop = Shadow {
            colour: hex(0, 0.12),
            y: 4.0,
            blur: 16.0,
            spread: 0.0,
        };
        let card = div()
            .flex()
            .flex_col()
            .min_w(px(size::CARD_W()))
            .px(px(pad_x))
            .py(px(pad_y))
            .rounded(px(size::CARD_RADIUS()))
            .bg(if t.dark { t.bg_2 } else { t.bg })
            .border_1()
            .border_color(t.line)
            .shadow(shadows(&[drop]))
            .whitespace_nowrap()
            .font_family(fonts::SANS)
            .text_size(px(text))
            .line_height(px(line))
            .text_color(t.text)
            .child(head)
            .children(body);
        hang(&mut self.1, window, (sp(12.0), sp(16.0)), card)
    }
}
