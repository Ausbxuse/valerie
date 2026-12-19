//! Keep place: an agent left scrolled up is found where it was left (the same row at the top,
//! as far into it) when it is opened again, also after a restart; one left at its end follows
//! its end.

use gpui::{ListOffset, px};
use valerie_proto::AgentId;

use super::view::AgentsView;
use crate::session::model::{Kept, Places};

/// The places kept and the one the open agent goes back to once its row comes in.
#[derive(Default)]
pub struct Place {
    kept: Places,
    pub back_to: Option<Kept>,
}

impl AgentsView {
    /// Where each agent was left, the open one's as it is now (for the session).
    pub fn places(&self) -> Places {
        let mut places = self.place.kept.clone();
        if let Some(id) = &self.state.open {
            set(&mut places, id, self.place_now());
        }
        places
    }

    /// The places of the last run (before its agent opens).
    pub fn set_places(&mut self, places: Places) {
        self.place.kept = places;
    }

    /// On a switch to `to`: keeps the open agent's place and arms `to`'s kept one.
    pub(super) fn keep_place(&mut self, to: &AgentId) {
        if self.state.open.as_ref() == Some(to) {
            return;
        }
        if let Some(from) = self.state.open.clone() {
            let now = self.place_now();
            set(&mut self.place.kept, &from, now);
        }
        self.place.back_to = self.place.kept.remove(&key(to));
    }

    /// The kept place, once its row is in the thread: the view goes there.
    pub(super) fn land_back(&mut self) {
        let Some(k) = &self.place.back_to else {
            return;
        };
        let Some(ix) = self.rows.iter().position(|r| r.key == k.key) else {
            return;
        };
        let into = px(k.into);
        self.place.back_to = None;
        self.list.scroll_to(ListOffset {
            item_ix: ix,
            offset_in_item: into,
        });
        self.follow.0 = false;
    }

    /// The row at the view's top and how far into it; none while it follows its end.
    fn place_now(&self) -> Option<Kept> {
        if self.follow.0 {
            return None;
        }
        let top = self.list.logical_scroll_top();
        let row = self.rows.get(top.item_ix)?;
        Some(Kept {
            key: row.key.clone(),
            into: f32::from(top.offset_in_item),
        })
    }
}

fn key(id: &AgentId) -> (String, u32) {
    (id.host.clone(), id.pid)
}

fn set(places: &mut Places, id: &AgentId, kept: Option<Kept>) {
    match kept {
        Some(k) => places.insert(key(id), k),
        None => places.remove(&key(id)),
    };
}
