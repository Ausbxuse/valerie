//! The picker's lists that are not at hand when it opens: the files' walk and the past sessions
//! put into the rows as they come, and whether the scope on screen has its list yet (a sheet
//! opened on it waits for it, `warm::Hold`).

use std::collections::HashSet;
use std::path::PathBuf;

use futures::StreamExt;
use gpui::{Context, Task};

use super::item::{Item, Kind};
use super::view::PickerView;
use super::{files, past};
use crate::warm::{self, Hold};

pub struct Lists {
    files: bool,
    past: bool,
    /// The scope the hold is for: another one (a prefix typed) has its own.
    scope: Option<Kind>,
    hold: Hold,
    /// The sheet has been on screen: it stays.
    shown: bool,
    walk: Task<()>,
}

impl Lists {
    /// Nothing to wait for (a field's sheet has its rows).
    pub fn at_hand(cx: &mut Context<PickerView>) -> Lists {
        Lists {
            files: true,
            past: true,
            scope: None,
            hold: Hold::new(cx),
            shown: false,
            walk: Task::ready(()),
        }
    }
}

impl PickerView {
    /// Starts the lists: the past sessions as last read (read again behind), the files under
    /// `roots` but `skip` (`media`: those a note embeds, to be embedded).
    pub(super) fn fetch(
        &mut self,
        roots: Vec<PathBuf>,
        skip: HashSet<PathBuf>,
        media: bool,
        cx: &mut Context<Self>,
    ) {
        self.lists.files = false;
        let had = warm::open(
            &past::KEPT,
            (),
            past::read,
            cx,
            |v: &mut Self, fresh, cx| v.pasts(fresh.unwrap_or_default(), cx),
        );
        self.lists.past = had.is_some();
        self.state
            .replace(Kind::Past, past::rows(had.unwrap_or_default()));
        self.lists.walk = walk(roots, skip, media, cx);
    }

    /// The past sessions read again: in place of the ones shown, unless their text is being
    /// searched (those rows are the search's) or there was no answer.
    fn pasts(&mut self, fresh: Vec<valerie_proto::past::Past>, cx: &mut Context<Self>) {
        self.lists.past = true;
        if !fresh.is_empty() && !self.state.found.any() {
            self.state.replace(Kind::Past, past::rows(fresh));
            self.follow_past(cx);
        }
    }

    /// The scope's list is in, as far as the sheet shows it.
    fn arrived(&self) -> bool {
        match self.state.scope() {
            Some(Kind::File) => self.lists.files || self.state.ranked.rows.len() >= self.state.rows,
            Some(Kind::Past) => self.lists.past,
            Some(k) if k.scoped_only() => self.nvim.came.contains(&k),
            _ => !self.git.awaited,
        }
    }

    /// Whether the scope's rows are still awaited, and whether the sheet stays off the screen
    /// for them (it was never on it).
    pub(super) fn waits(&mut self, cx: &mut Context<Self>) -> (bool, bool) {
        let scope = self.state.scope();
        if scope != self.lists.scope {
            (self.lists.scope, self.lists.hold) = (scope, Hold::new(cx));
        }
        let ready = self.arrived();
        let waits = self.lists.hold.waits(ready);
        self.lists.shown |= !waits;
        (waits, !self.lists.shown)
    }
}

/// Streams the walk's files into the rows, taking every batch waiting before ranking again.
fn walk(
    roots: Vec<PathBuf>,
    skip: HashSet<PathBuf>,
    media: bool,
    cx: &mut Context<PickerView>,
) -> Task<()> {
    let (tx, mut rx) = futures::channel::mpsc::unbounded::<Vec<Item>>();
    files::walk(roots, skip, tx);
    cx.spawn(async move |this, cx| {
        while let Some(mut batch) = rx.next().await {
            while let Ok(more) = rx.try_recv() {
                batch.extend(more);
            }
            if media {
                batch = batch.into_iter().filter_map(files::media).collect();
            }
            let alive = this.update(cx, |v, cx| {
                v.state.extend(batch);
                v.follow_past(cx);
                cx.notify();
            });
            if alive.is_err() {
                return;
            }
        }
        let _ = this.update(cx, |v, cx| {
            v.lists.files = true;
            cx.notify();
        });
    })
}
