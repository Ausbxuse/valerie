//! The corner's clock (iter-864's): the weekday dim, then HH:MM whose changed digits roll in;
//! its note names the date and the ISO week, the build under them.

use gpui::{Div, FontWeight, Stateful, div, prelude::*, px};

use super::tween::Eased;
use super::{card, cards};
use crate::theme::{Theme, size};

pub fn clock(e: &Eased, t: &Theme) -> Stateful<Div> {
    let now = chrono::Local::now();
    div()
        .id("st-time")
        .flex()
        .flex_none()
        .items_center()
        .gap(px(size::cp(5.0)))
        .text_size(px(size::ST_FS()))
        .child(
            div()
                .text_color(t.bar_muted)
                .font_weight(FontWeight::NORMAL)
                .child(now.format("%a").to_string()),
        )
        // iter-864's clock D: the time in the bars' label-on ink ([bar] label_on = accent)
        .child(
            div()
                .text_color(t.status().label_on)
                .font_weight(FontWeight::MEDIUM)
                .child(e.roll("time", now.format("%H:%M").to_string(), size::ST_FS())),
        )
        .tooltip(card::note(format!(
            "{}\nbuild {}",
            cards::date_tip(now.date_naive()),
            crate::update::build()
        )))
}
