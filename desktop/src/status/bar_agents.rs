//! The corner's agents module (iter-864's): the working ring, the asking `!`, the finished check,
//! each with its count (the working one with its subagents at work in brackets), its note naming
//! them ("2 working · 1 needs you").

use gpui::{Div, Stateful, div, prelude::*, px};

use super::bar::{module, note, slot};
use super::fit::Counts;
use super::tween::Eased;
use super::{cards, ring};
use crate::mover::{Over, Place, over};
use crate::theme::{Theme, size};

thread_local! {
    /// The working ring's room in the corner: the shell draws the ring over it (`work_over`), so
    /// its turning never draws the bar again (the bar's ~3 ms a tick at 2560x1600).
    static WORK: Place = Place::default();
}

/// The working ring's room.
fn work_room() -> Div {
    let room = WORK.with(|p| p.mark());
    div().flex_none().size(px(size::ST_MARK())).child(room)
}

/// The corner is drawn again: the ring has no room until the corner keeps one.
pub(super) fn unplace() {
    WORK.with(Place::clear);
}

/// The working ring over its room in the corner (nothing while there is none): still, as
/// iter-864's corner drew it (the thread's and header's marks are the ones that turn).
pub fn work_over(t: &Theme) -> Over {
    let ring = ring::work_still(t.mark_work);
    WORK.with(|room| over(room, ring.into_any_element()))
}

pub(super) fn agents(c: Counts, e: &Eased, t: &Theme) -> Stateful<Div> {
    let Counts {
        work,
        asks,
        done,
        subs,
    } = c;
    let groups = [
        ("work", work, work_room(), t.mark_work),
        ("asks", asks, ring::need(t.mark_need), t.mark_need),
        ("done", done, ring::done(t.mark_done), t.mark_done),
    ];
    let fig = size::ST_FS() * 0.6;
    let mut d = module("st-agents", note(cards::agents_tip(work, asks, done)))
        .gap(px(size::ST_MARK_GAP()))
        .px(px(size::ST_MARK_GAP()))
        .text_size(px(size::ST_FS()));
    let shown = c.groups();
    let groups = (groups.into_iter()).filter(|g| shown.iter().any(|s| s.0 == g.0));
    for (key, count, mark, c) in groups {
        let digits = count.to_string();
        let n = digits.len();
        let mut count = slot(n, fig, c, false).child(e.roll(key, digits, size::ST_FS()));
        if key == "work" {
            // the spinner fills its box: a little more room before the count
            count = count.ml(px(size::ST_WORK_PAD()));
        }
        d = d.child(mark).child(count);
        // the working count's subagents at work in brackets close after it: "3 (2)"
        if key == "work" && subs > 0 {
            let inner = format!("({subs})");
            let n = inner.len();
            let subs = slot(n, fig, c, false).child(e.roll("subs", inner, size::ST_FS()));
            d = d.child(subs.ml(px(size::ST_SUBS_GAP() - size::ST_MARK_GAP())));
        }
    }
    d
}
