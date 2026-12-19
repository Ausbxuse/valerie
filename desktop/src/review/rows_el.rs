//! How the review column looks (iter-864's): one row of the turn (agent, files, +added −removed)
//! with its keys at the right, then one line each for a file, a hunk's header and its lines, edge
//! to edge in the file's colours with the new file's line numbers; only the rows on screen are
//! built, the cursor's marked while the column has the keys.

use std::ops::Range;

use gpui::{
    AnyElement, Context, Div, FontWeight, ScrollStrategy, div, prelude::*, px, uniform_list,
};
use valerie_proto::Change;

use super::model::{Row, header, new_before};
use super::view::ReviewView;
use crate::syntax::{self, Block};
use crate::term::paint::face;
use crate::theme::Theme;
use crate::theme::size::{HAIRLINE, SHEET_HEADER, dp};

// iter-864's lengths at its default scale: `code_small` type, the gutter, the +/- column.
const FONT: f32 = 9.5;
const LINE: f32 = 14.0;
const PAD: f32 = 10.0;
const GUTTER: f32 = 40.0;
const SIGN: f32 = 14.0;
/// Rows kept between the cursor and the edges.
const MARGIN: usize = 3;

fn counts(added: u32, removed: u32, t: &Theme) -> [Div; 2] {
    [
        div().text_color(t.green).child(format!("+{added}")),
        div().text_color(t.red).child(format!("−{removed}")),
    ]
}

impl ReviewView {
    /// The turn's row under the column's header.
    pub(super) fn summary(&self, t: &Theme) -> Div {
        let files = &self.review.files;
        let s = if files.len() == 1 { "" } else { "s" };
        let each = files.iter().map(|f| f.counts());
        let (added, removed) = each.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        let what = format!("{} · last turn · {} file{s}", self.who, files.len());
        let title = div().text_color(t.text).font_weight(FontWeight::MEDIUM);
        div()
            .h(px(SHEET_HEADER()))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(dp(PAD)))
            .px(px(dp(PAD)))
            .border_b(px(HAIRLINE))
            .border_color(t.line)
            .text_size(px(dp(FONT)))
            .text_color(t.text_2)
            .whitespace_nowrap()
            .overflow_hidden()
            .child(title.child("Review"))
            .child(what)
            .children(counts(added, removed, t))
            .child(div().flex_1())
            .child(
                div()
                    .text_color(t.text_3)
                    .child("]c [c  x revert  X whole turn  ⏎ open  ga send"),
            )
    }

    /// The cursor's row on screen, a few rows from the edges.
    pub(super) fn reveal(&self) {
        let (at, last) = (self.review.at, self.review.rows.len().saturating_sub(1));
        let margin = MARGIN.min(self.review.fit / 4);
        let top = self.top();
        let to = if at < top + margin {
            (at.saturating_sub(margin), ScrollStrategy::Top)
        } else if at + margin >= top + self.review.fit {
            ((at + margin).min(last), ScrollStrategy::Bottom)
        } else {
            return;
        };
        self.scroll.scroll_to_item(to.0, to.1);
    }

    /// The first row on screen.
    fn top(&self) -> usize {
        let y = -f32::from(self.scroll.0.borrow().base_handle.offset().y);
        (y / dp(LINE)).round().max(0.0) as usize
    }

    pub(super) fn rows(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let draw = cx.processor(|v: &mut Self, range: Range<usize>, window, cx| {
            let h = v.scroll.0.borrow().base_handle.bounds().size.height;
            v.review.fit = ((f32::from(h) / dp(LINE)) as usize).max(1);
            let t = Theme::current(window).conversation();
            let focused = gpui::Focusable::focus_handle(v, cx).is_focused(window);
            v.visible(range, focused, &t)
        });
        let list = uniform_list("review-rows", self.review.rows.len(), draw);
        div()
            .flex_1()
            .min_h_0()
            .pt(px(dp(6.0)))
            .font(face(false, false))
            .text_size(px(dp(FONT)))
            .line_height(px(dp(LINE)))
            .child(list.track_scroll(&self.scroll).size_full())
    }

    /// The rows `range`, each hunk's colours asked for once.
    fn visible(&self, range: Range<usize>, focused: bool, t: &Theme) -> Vec<AnyElement> {
        let mut hunk = None;
        let mut colours = None;
        let each = range.map(|i| {
            let row = self.review.rows[i];
            if let Row::Line(f, h, _) = row
                && hunk != Some((f, h))
            {
                hunk = Some((f, h));
                colours = syntax::file_spans(&self.names[f], &self.code[f][h], t.dark);
            }
            let el = self.row(row, colours.as_ref(), t);
            let on = focused && i == self.review.at;
            el.when(on, |d| {
                d.bg(t.text.opacity(0.09))
                    .border_l_2()
                    .border_color(t.accent)
            })
            .into_any_element()
        });
        each.collect()
    }

    fn row(&self, row: Row, colours: Option<&Block>, t: &Theme) -> Div {
        let base = div()
            .h(px(dp(LINE)))
            .w_full()
            .flex()
            .whitespace_nowrap()
            .overflow_hidden()
            .pr(px(dp(PAD)));
        match row {
            Row::Gap => base,
            Row::File(f) => {
                let (added, removed) = self.review.files[f].counts();
                let name = div().text_color(t.text).font_weight(FontWeight::MEDIUM);
                base.pl(px(dp(PAD)))
                    .gap(px(dp(PAD)))
                    .child(name.child(self.names[f].clone()))
                    .children(counts(added, removed, t))
            }
            Row::Hunk(f, h) => {
                let gone = self.review.reverted.contains(&(f, h));
                let head = header(&self.review.files[f].hunks[h], self.review.start((f, h)));
                base.pl(px(dp(GUTTER + SIGN)))
                    .gap(px(dp(PAD)))
                    .bg(t.text_3.opacity(0.07))
                    .child(div().text_color(t.text_3).child(head))
                    .when(gone, |d| {
                        d.child(div().text_color(t.yellow).child("reverted"))
                    })
            }
            Row::Line(f, h, l) => self.line(base, (f, h, l), colours, t),
        }
    }

    fn line(
        &self,
        base: Div,
        (f, h, l): (usize, usize, usize),
        colours: Option<&Block>,
        t: &Theme,
    ) -> Div {
        let hunk = &self.review.files[f].hunks[h];
        let gone = self.review.reverted.contains(&(f, h));
        let change = hunk.lines[l].change;
        let (sign, ink, tint) = match change {
            Change::Added => ("+", t.green, Some(t.diff_add)),
            Change::Removed => ("−", t.red, Some(t.diff_del)),
            _ => ("", t.text, None),
        };
        let number = match change {
            Change::Removed => String::new(),
            _ => (self.review.start((f, h)) + new_before(hunk, l)).to_string(),
        };
        let number = div()
            .w(px(dp(GUTTER)))
            .flex_none()
            .pr(px(dp(PAD)))
            .flex()
            .justify_end()
            .text_color(t.text_3.opacity(if t.dark { 0.6 } else { 0.75 }))
            .child(number);
        let spans = colours.and_then(|c| c.get(l));
        base.when_some(tint.filter(|_| !gone), |d, c| d.bg(c))
            .when(gone, |d| d.opacity(0.45))
            .child(number)
            .child(
                div()
                    .w(px(dp(SIGN)))
                    .flex_none()
                    .text_color(ink)
                    .child(sign),
            )
            .child(
                div()
                    .text_color(t.text)
                    .child(syntax::line(&self.code[f][h][l], spans)),
            )
    }
}
