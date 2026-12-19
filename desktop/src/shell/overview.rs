//! `Alt-Tab`: the windows overview over the window, its rows read from the windows (`desks`) and
//! their strips, each card's last lines read once as it opens (an agent not opened this run: the
//! last messages its list entry carries); the picked card's window is shown
//! with that column focused.

use gpui::{Context, Window, prelude::*};
use valerie_proto::Status;

use super::deskops::Parked;
use super::desks::Desk;
use super::overlay::Overlay;
use super::shown::folder_name;
use super::strip::{AGENT, Strip};
use super::view::{Shell, Slot};
use crate::overview::glimpse;
use crate::overview::model::{Card, Mark, Row};
use crate::overview::view::{OverviewEvent, OverviewView};
use crate::theme::size;

impl Shell {
    pub(super) fn open_overview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let vp = window.viewport_size();
        let stage_w = vp.width / gpui::px(1.0) - size::RAIL_W();
        let sheet_h = vp.height / gpui::px(1.0) - size::BAR_H() - size::SHEET_MARGIN();
        let at = self.desks.at();
        let rows: Vec<Row> = (self.desks.list().iter().enumerate())
            .map(|(i, d)| {
                let (strip, sheets) = self.window_columns(i);
                self.overview_row(d, strip, sheets, stage_w / sheet_h.max(1.0), cx)
            })
            .collect();
        let focused = self.strip.focused();
        let col = self.strip.ids().position(|id| id == focused).unwrap_or(0);
        let view = cx.new(|cx| OverviewView::new(rows, at, col, window, cx));
        let sub = cx.subscribe_in(&view, window, |this, _, ev: &OverviewEvent, window, cx| {
            this.close_overlay(window, cx);
            if let OverviewEvent::Go(to, col) = *ev {
                this.go_desk(to, window, cx);
                this.strip.focus(col);
                this.settle(window, cx);
            }
        });
        self.overlay = Some(Overlay::Overview { view, _sub: sub });
        cx.notify();
    }

    /// One window's row: its agent's name (or its folder's), tinted by its state; its columns.
    fn overview_row(
        &self,
        d: &Desk<Parked>,
        strip: &Strip,
        sheets: &[Slot],
        stage: f32,
        cx: &gpui::App,
    ) -> Row {
        let list = &self.agents.read(cx).state().list;
        let agent = d
            .agent
            .as_ref()
            .and_then(|id| list.iter().find(|a| a.id() == *id));
        let name = self.name_of(d, cx);
        let mark = match agent.map(|a| &a.status) {
            Some(Status::Busy) => Mark::Work,
            Some(Status::Waiting) => Mark::Asks,
            _ => Mark::Plain,
        };
        let n = size::OVERVIEW_LINES();
        let talk = d
            .agent
            .as_ref()
            .map(|id| self.agents.read(cx).state().glimpse(id))
            .filter(|seen| !seen.is_empty());
        let listed = agent.map(|a| a.last.as_slice());
        let talk = glimpse::agent(talk.or(listed).unwrap_or_default(), n);
        let cards = strip.widths().into_iter().map(|(col, share, max)| {
            let sheet = sheets.iter().find(|s| s.id == col);
            let header = sheet.map(|s| s.sheet.header(cx));
            let lines = match sheet {
                _ if col == AGENT => talk.clone(),
                Some(s) => glimpse::term(s.sheet.preview(n, cx)),
                None => Vec::new(),
            };
            let (glyph, label) = match header {
                _ if col == AGENT => ("rail-chat", name.clone()),
                Some(h) if matches!(h.mode, "TERM" | "COPY" | "HINT" | "PRFX") => {
                    ("col-term", folder_name(&h.place))
                }
                Some(h) => ("file", folder_name(&h.place)),
                None => ("file", String::new()),
            };
            // iter-864 drew the agent's card at its width before a column beside it was fitted
            // in: the whole window.
            let share = if max || col == AGENT { 1.0 } else { share };
            Card {
                col,
                glyph,
                label,
                aspect: share * stage,
                lines,
            }
        });
        let cards = cards.collect();
        Row { name, mark, cards }
    }
}
