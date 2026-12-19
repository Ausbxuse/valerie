//! The inbox drawn as iter-864's: the "inbox" tag and how many ask, then one row per agent: its
//! name and folder, what it asked in its own words and its question's choices; an answered one
//! folds to one line with the choice and what it does now.

use std::rc::Rc;

use gpui::{AnyElement, App, Context, Div, FontWeight, SharedString, Window, div, prelude::*, px};
use valerie_proto::Status;

use super::state::Row;
use super::view::InboxView;
use crate::agents::ask;
use crate::fonts::MONO;
use crate::icons::icon;
use crate::newtask::draw::{card, layer, quiet, tag};
use crate::theme::{Theme, size as sz};

impl InboxView {
    pub(super) fn sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let ready = self.state.asked();
        let hidden = self.hold.waits(ready);
        let t = Theme::current(window);
        let open = self.state.open_count();
        let summary = if open > 0 {
            format!("{open} asking")
        } else {
            String::new()
        };
        let head = div()
            .h(px(sz::OVER_HEAD()))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(sz::OVER_ROW_X()))
            .pl(px(sz::OVER_INSET() * 1.5))
            .border_b_1()
            .border_color(t.line)
            .child(tag("inbox", &t))
            .child(div().text_color(t.text_2).child(summary));
        let rows = self.state.rows.iter().enumerate();
        let rows: Vec<AnyElement> = rows.map(|(i, r)| self.row(r, i, &t, cx)).collect();
        let empty = rows.is_empty().then(|| {
            let line = quiet(&t).p(px(sz::OVER_ROW_X()));
            line.child("Nothing waits for you")
        });
        let list = div()
            .id("inbox-list")
            .track_scroll(&self.scroll)
            .flex_shrink()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(sz::OVER_INSET()))
            .flex()
            .flex_col()
            .gap(px(2.0))
            .children(rows)
            .children(empty);
        let note = self.note.clone().map(|n| {
            let line = quiet(&t).px(px(sz::OVER_ROW_X())).pb(px(sz::OVER_INSET()));
            line.text_color(t.red).child(n)
        });
        let card = card(&t, window).when(hidden, |d| d.opacity(0.0));
        layer().child(card.child(head).child(list).children(note))
    }

    fn row(&self, r: &Row, i: usize, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let lit = i == self.state.sel;
        let open = r.open();
        let mut el = div()
            .flex()
            .flex_col()
            .px(px(sz::OVER_ROW_X() - sz::OVER_INSET()))
            .py(px(sz::OVER_INSET()))
            .rounded(px(sz::OVER_CHIP_RADIUS()))
            .when(lit, |d| d.bg(t.text.opacity(0.035)))
            .child(head(r, t));
        if open {
            let said = r.said.clone().filter(|_| !own_question(r));
            el = el.children(said.map(|q| div().mt(px(sz::OVER_INSET() * 0.5)).child(q)));
            if let Some(a) = &r.ask {
                let at = if lit { a.selected } else { usize::MAX };
                let block = ask::block(a, (at, ""), t, self.on_answer(r.agent.id(), cx));
                el = el.child(div().mt(px(sz::OVER_INSET())).child(block));
            }
        }
        el.into_any_element()
    }

    fn on_answer(
        &self,
        id: valerie_proto::AgentId,
        cx: &mut Context<Self>,
    ) -> crate::agents::rows::OnKey {
        let this = cx.entity().downgrade();
        Rc::new(move |key: &str, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |v, cx| v.clicked(&id, key, cx));
        })
    }
}

/// The question block says it itself: its title or details end in `?`.
fn own_question(r: &Row) -> bool {
    let asks = |l: &str| l.trim_end().ends_with('?');
    r.ask.as_ref().is_some_and(|a| asks(&a.title))
}

/// The agent's mark, name and folder; folded, the answer given and what it does now.
fn head(r: &Row, t: &Theme) -> Div {
    let a = &r.agent;
    let folder = a.cwd.rsplit('/').find(|s| !s.is_empty()).unwrap_or("/");
    let name = if a.name.is_empty() { folder } else { &a.name };
    let mark = match r.open() {
        true => div()
            .size(px(sz::DOT()))
            .rounded_full()
            .border(px(1.5))
            .border_color(t.yellow),
        false => div().size(px(sz::DOT())).rounded_full().bg(t.mark_idle),
    };
    let now = match a.status {
        Status::Busy => "working",
        Status::Idle => "idle",
        Status::Waiting if r.answered.is_some() => "sent",
        Status::Waiting => "",
    };
    let folded = r.answered.clone().filter(|_| !r.open()).map(|label| {
        let tick = icon("tick").size(px(sz::CAPTION().1)).text_color(t.green);
        let words = div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis();
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .justify_end()
            .items_center()
            .gap(px(sz::OVER_INSET() * 0.5))
            .child(tick)
            .child(words.child(SharedString::from(format!("{label} · {now}"))))
    });
    let quiet_now = (r.answered.is_none() && !r.open()).then(|| quiet(t).child(now));
    div()
        .flex()
        .items_center()
        .gap(px(sz::OVER_INSET()))
        .text_size(px(sz::SMALL().0))
        .line_height(px(sz::SMALL().1))
        .child(mark.flex_none())
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::MEDIUM)
                .child(name.to_owned()),
        )
        .child(quiet(t).font_family(MONO).child(folder.to_owned()))
        .children(folded.map(|f| f.text_color(t.text_3)))
        .children(quiet_now)
}
