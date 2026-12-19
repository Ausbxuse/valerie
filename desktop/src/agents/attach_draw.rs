//! The composer's `@` / `/` popup drawn above the reply card: section headers and rows, the
//! matched letters marked, the selected row lit.

use gpui::{
    AnyElement, Context, Div, FontWeight, MouseButton, Stateful, StyledText, canvas, div,
    prelude::*, px,
};

use super::attach::{MenuKind, Popup, Row};
use super::composer_view::ComposerView;
use crate::icons;
use crate::theme::{Theme, shadows, size as sz};
use crate::typing::run;

impl ComposerView {
    /// The open menu, over the thread above the card; anchored at the card's top edge.
    pub(super) fn menu_el(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.menu_sync();
        let card_x = self.menu.card_x.clone();
        let probe = canvas(
            move |b, _, _| card_x.set(f32::from(b.origin.x)),
            |_, _, _, _| (),
        )
        .absolute()
        .size_full();
        let pop = self.menu.popup.as_ref().filter(|p| !p.rows.is_empty());
        let Some(pop) = pop else {
            return Some(probe.into_any_element());
        };
        let card_w = self.card_w.get();
        let (w, left) = match pop.kind {
            MenuKind::At => {
                let x = self.menu.token_x.unwrap_or(0.0) - self.menu.card_x.get();
                (sz::MENU_AT_W(), x - sz::MENU_ROW_PAD())
            }
            MenuKind::Slash => (sz::MENU_SLASH_W(), sz::MENU_GAP()),
        };
        let left = left.min(card_w - w).max(0.0);
        let menu = frame("composer-menu", w, t).children(rows(pop, t, cx));
        let at = div()
            .absolute()
            .bottom_full()
            .left(px(left))
            .pb(px(sz::MENU_GAP()))
            .child(menu);
        Some(
            div()
                .absolute()
                .size_full()
                .child(probe)
                .child(at)
                .into_any_element(),
        )
    }
}

/// A composer menu's card over the thread: `w` wide, a column of rows.
pub(super) fn frame(id: &'static str, w: f32, t: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .occlude()
        .w(px(w))
        .p(px(sz::MENU_PAD()))
        .rounded(px(sz::MENU_RADIUS()))
        .border_1()
        .border_color(t.composer_ring)
        .bg(t.composer)
        .shadow(shadows(&t.composer_shadow))
        .text_size(px(sz::MENU_FONT()))
        .flex()
        .flex_col()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

pub(super) fn section(s: &str, t: &Theme) -> AnyElement {
    let d = div()
        .px(px(sz::MENU_ROW_PAD()))
        .pt(px(sz::MENU_GAP()))
        .pb(px(sz::MENU_GAP() / 2.0));
    d.text_size(px(sz::MENU_SECTION()))
        .text_color(t.text_3)
        .child(s.to_string())
        .into_any_element()
}

/// The name with the matched letters in the accent, medium weight.
fn name_el(r: &Row, t: &Theme) -> StyledText {
    let runs = r.name.char_indices().map(|(b, ch)| {
        let hit = r.hits.contains(&b);
        let mut run = run(ch.len_utf8(), if hit { t.accent } else { t.text }, None);
        if hit {
            run.font.weight = FontWeight::MEDIUM;
        }
        run
    });
    StyledText::new(r.name.clone()).with_runs(runs.collect())
}

/// The composer menus' row under the keys or the pointer (iter-864's `hov`: #2c2c2c on the dark
/// menu, #f2f2f2 on the light one).
pub fn selected(t: &Theme) -> gpui::Hsla {
    t.hover.alpha(0.05)
}

fn rows(pop: &Popup, t: &Theme, cx: &mut Context<ComposerView>) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let mut last = "";
    for (i, r) in pop.rows.iter().enumerate() {
        if r.section != last {
            out.push(section(r.section, t));
            last = r.section;
        }
        let pick = r.pick.clone();
        let hover = selected(t);
        let detail = div().min_w_0().overflow_hidden().text_ellipsis();
        let detail = detail
            .text_size(px(sz::MENU_DETAIL()))
            .text_color(t.text_3)
            .child(r.detail.clone());
        let row = div()
            .id(("composer-menu-row", i))
            .flex()
            .items_center()
            .gap(px(sz::MENU_ROW_PAD()))
            .h(px(sz::MENU_ROW_H()))
            .px(px(sz::MENU_ROW_PAD()))
            .rounded(px(sz::MENU_ROW_RADIUS()))
            .whitespace_nowrap()
            .when(i == pop.sel, |d| d.bg(hover))
            .cursor_pointer()
            .hover(move |d| d.bg(hover))
            .child(
                icons::icon(r.icon)
                    .size(px(sz::MENU_ICON()))
                    .flex_none()
                    .text_color(t.text_2),
            )
            .child(div().flex_none().child(name_el(r, t)))
            .child(detail)
            .on_click(cx.listener(move |v, _, _, cx| {
                v.pick(pick.clone(), true, cx);
                cx.notify();
            }));
        out.push(row.into_any_element());
    }
    out
}
