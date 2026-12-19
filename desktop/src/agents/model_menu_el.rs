//! The model menu drawn over the thread, right-aligned above the pill (iter-864's look): a
//! "Model" section of rows (a tick on the one in use, its words beside it) and an "Effort"
//! segmented row for the highlighted model.

use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use valerie_proto::models::effort_label;

use super::attach_draw::{frame, section};
use super::composer_view::ComposerView;
use super::model_menu::Menu;
use crate::icons::icon;
use crate::theme::{Theme, shadows, size as sz};

impl ComposerView {
    pub(super) fn model_menu_el(
        &mut self,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.models.menu.is_open() {
            return None;
        }
        let ready = self.models.menu != Menu::Loading;
        let hidden = self.models.hold.as_mut().is_some_and(|h| h.waits(ready));
        let menu =
            frame("composer-model-menu", sz::MENU_SLASH_W(), t).children(self.model_body(t, cx));
        let at = div()
            .absolute()
            .bottom_full()
            .right_0()
            .pb(px(sz::MENU_GAP()))
            .when(hidden, |d| d.opacity(0.0));
        Some(at.child(menu).into_any_element())
    }

    fn model_body(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = vec![section("Model", t)];
        let quiet = |s: &str| {
            let d = div().px(px(sz::MENU_ROW_PAD())).py(px(sz::MENU_GAP()));
            d.text_size(px(sz::MENU_DETAIL()))
                .text_color(t.text_3)
                .child(s.to_owned())
                .into_any_element()
        };
        match &self.models.menu {
            Menu::Closed => {}
            Menu::Loading => out.push(quiet("Asking the agent…")),
            Menu::Failed(why) => out.push(quiet(why)),
            Menu::Ready {
                settings,
                sel,
                effort,
                busy,
            } => {
                for (i, m) in settings.models.iter().enumerate() {
                    let used = m.id == settings.model;
                    out.push(model_row(i, *sel, used, &m.label, &m.description, t, cx));
                }
                let efforts = settings
                    .models
                    .get(*sel)
                    .map(|m| m.efforts.clone())
                    .unwrap_or_default();
                if !efforts.is_empty() {
                    out.push(
                        div()
                            .h(px(1.0))
                            .my(px(sz::MENU_GAP() / 2.0))
                            .bg(t.rule)
                            .into_any_element(),
                    );
                    out.push(section("Effort", t));
                    out.push(efforts_el(&efforts, effort.as_deref(), t, cx));
                }
                if *busy {
                    out.push(quiet("Switching…"));
                }
            }
        }
        out
    }
}

fn model_row(
    i: usize,
    sel: usize,
    used: bool,
    label: &str,
    words: &str,
    t: &Theme,
    cx: &mut Context<ComposerView>,
) -> AnyElement {
    let hover = super::attach_draw::selected(t);
    let tick = div()
        .w(px(sz::MENU_ICON()))
        .flex_none()
        .flex()
        .justify_center();
    let tick =
        tick.children(used.then(|| icon("tick").size(px(sz::MENU_ICON())).text_color(t.text)));
    let detail = div().min_w_0().overflow_hidden().text_ellipsis();
    let detail = detail
        .text_size(px(sz::MENU_DETAIL()))
        .text_color(t.text_3)
        .child(words.to_owned());
    div()
        .id(("composer-model-row", i))
        .flex()
        .items_center()
        .gap(px(sz::MENU_ROW_PAD()))
        .h(px(sz::MENU_ROW_H()))
        .px(px(sz::MENU_ROW_PAD()))
        .rounded(px(sz::MENU_ROW_RADIUS()))
        .whitespace_nowrap()
        .when(i == sel, |d| d.bg(hover))
        .cursor_pointer()
        .hover(move |d| d.bg(hover))
        .child(tick)
        .child(div().flex_none().text_color(t.text).child(label.to_owned()))
        .child(detail)
        .on_click(cx.listener(move |v, _, _, cx| {
            v.models.menu.move_model(i as isize - sel as isize);
            v.apply_model(cx);
        }))
        .into_any_element()
}

/// The effort levels as one segmented row; the chosen one raised.
fn efforts_el(
    efforts: &[String],
    on: Option<&str>,
    t: &Theme,
    cx: &mut Context<ComposerView>,
) -> AnyElement {
    let at = |e: &str| efforts.iter().position(|x| x == e).unwrap_or(0) as isize;
    let now = on.map_or(0, at);
    let segs = efforts.iter().map(|e| {
        let lit = on == Some(e.as_str());
        let d = at(e) - now;
        div()
            .id(SharedString::from(format!("composer-effort-{e}")))
            .flex_1()
            .h(px(sz::MENU_ROW_H() - sz::MENU_GAP()))
            .rounded(px(sz::MENU_ROW_RADIUS()))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(sz::MENU_DETAIL()))
            .whitespace_nowrap()
            .text_color(if lit { t.text } else { t.text_2 })
            .when(lit, |s| {
                s.bg(t.composer).shadow(shadows(&t.composer_shadow))
            })
            .cursor_pointer()
            .child(effort_label(e))
            .on_click(cx.listener(move |v, _, _, cx| {
                v.models.menu.move_effort(d);
                v.apply_model(cx);
            }))
    });
    let row = div()
        .flex()
        .gap(px(2.0))
        .p(px(3.0))
        .mb(px(sz::MENU_GAP() / 2.0));
    row.rounded(px(sz::MENU_ROW_RADIUS()))
        .bg(t.hover)
        .children(segs)
        .into_any_element()
}
