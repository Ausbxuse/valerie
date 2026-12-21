//! The strip of columns (niri's scrolling layout): their order, widths and focus, and the scroll
//! that keeps the focused column in view. A window's agent column is always first and never
//! closes; a window without an agent (`Strip::bare`) starts empty and keeps its last column.

use super::keymap::Action;

pub type ColId = u64;

/// The agent conversation's column.
pub const AGENT: ColId = 0;

/// `Alt-0` cycles these shares of the window; the agent column its own.
const PRESETS: [f32; 3] = [1.0 / 3.0, 0.5, 2.0 / 3.0];
const AGENT_PRESETS: [f32; 3] = [1.0, 2.0 / 3.0, 0.5];
/// Largest automatic share for the agent when a column opens beside it.
const AGENT_BESIDE: f32 = 2.0 / 3.0;
/// `Alt-=` / `Alt--` step, and the narrowest shares.
const STEP: f32 = 0.1;
const MIN: f32 = 0.1;
const AGENT_MIN: f32 = 0.3;

#[derive(Clone, Debug, PartialEq)]
struct Col {
    id: ColId,
    /// A share of the window (three thirds fit exactly, gaps counted).
    share: f32,
    max: bool,
}

/// One column's place in the viewport, in px: `x` may lie off either edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub id: ColId,
    pub x: f32,
    pub w: f32,
    /// Top and bottom as fractions of the stage's height (a stacked view).
    pub y: [f32; 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Strip {
    cols: Vec<Col>,
    focus: usize,
    /// The column `Alt-d` goes back to from the agent's.
    back: Option<ColId>,
    /// The column focused before this one, the agent's too (`prefix ;`).
    prev: Option<ColId>,
    /// The viewport's left edge in strip px.
    view: f32,
    next: ColId,
    /// The first column is the agent's.
    agent: bool,
    pub views: crate::views::model::Views,
}

impl Default for Strip {
    fn default() -> Self {
        let agent = Col {
            id: AGENT,
            share: 1.0,
            max: false,
        };
        Strip {
            cols: vec![agent],
            focus: 0,
            back: None,
            prev: None,
            view: 0.0,
            next: AGENT + 1,
            agent: true,
            views: Default::default(),
        }
    }
}

impl Strip {
    /// A window without an agent: no columns until one opens.
    pub fn bare() -> Self {
        Strip {
            cols: Vec::new(),
            agent: false,
            ..Strip::default()
        }
    }

    /// Whether the `at`th column is the agent's.
    fn is_agent(&self, at: usize) -> bool {
        self.agent && at == 0
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.cols.is_empty()
    }

    /// A new column right of the focused one, focused; its id. Opened from the whole-window
    /// agent column, the agent makes room for the requested width.
    pub fn open(&mut self, share: f32) -> ColId {
        let share = share.clamp(MIN, 1.0);
        self.make_room(share);
        let id = self.next;
        self.next += 1;
        let col = Col {
            id,
            share,
            max: false,
        };
        let at = if self.cols.is_empty() {
            0
        } else {
            self.focus + 1
        };
        self.cols.insert(at, col);
        self.set_focus(at);
        id
    }

    /// The focused column; an empty window's is the agent's place, which no column holds.
    pub fn focused(&self) -> ColId {
        self.cols.get(self.focus).map_or(AGENT, |c| c.id)
    }

    /// Each column's id, share and whether it fills the window, in order.
    pub fn widths(&self) -> Vec<(ColId, f32, bool)> {
        self.cols.iter().map(|c| (c.id, c.share, c.max)).collect()
    }

    /// Gives the columns, in order, these widths (a restored session) and focuses the `focus`th.
    pub fn set_widths(&mut self, widths: &[(f32, bool)], focus: usize) {
        for (col, (share, max)) in self.cols.iter_mut().zip(widths) {
            col.share = share.clamp(MIN, 1.0);
            col.max = *max;
        }
        // Older sessions saved the automatic ⅔ + ½ split. Neither side could
        // show its neighbour, since the renderer hides partially visible sheets.
        if self.agent
            && let [agent, other] = &mut self.cols[..]
            && !agent.max
            && !other.max
            && agent.share == AGENT_BESIDE
            && other.share == 0.5
        {
            agent.share = 1.0 - other.share;
        }
        self.set_focus(focus.min(self.cols.len().saturating_sub(1)));
    }

    /// The column left last, other than the agent's (where `Alt-d` goes back to).
    pub fn back(&self) -> Option<ColId> {
        self.back.filter(|id| self.cols.iter().any(|c| c.id == *id))
    }

    pub fn ids(&self) -> impl Iterator<Item = ColId> + '_ {
        self.cols.iter().map(|c| c.id)
    }

    /// Focuses a column by id (the agent's when a rail tile opens it).
    pub fn focus(&mut self, id: ColId) {
        if let Some(at) = self.cols.iter().position(|c| c.id == id) {
            self.set_focus(at);
        }
    }

    /// Carries out a column action; the agent ones leave the strip alone.
    pub fn apply(&mut self, action: Action) {
        if self.cols.is_empty() || self.views_key(action) {
            return;
        }
        let f = self.focus;
        let last = self.cols.len() - 1;
        // the agent column stays first
        let first = usize::from(self.agent);
        match action {
            Action::FocusLeft if f > 0 => self.set_focus(f - 1),
            Action::FocusRight if f < last => self.set_focus(f + 1),
            Action::MoveLeft if f > first => self.swap(f, f - 1),
            Action::MoveRight if f >= first && f < last => self.swap(f, f + 1),
            Action::Maximise => self.cols[f].max = !self.cols[f].max,
            Action::Wider => self.step(STEP),
            Action::Narrower => self.step(-STEP),
            Action::WidthPreset => self.preset(),
            Action::DividerLeft => self.divider(-STEP),
            Action::DividerRight => self.divider(STEP),
            Action::EqualSplit => self.balance(),
            Action::Close => self.close(self.cols[f].id),
            Action::FocusPrevious => {
                if let Some(id) = self.prev {
                    self.focus(id);
                }
            }
            Action::ToggleAgent if !self.agent => {}
            Action::ToggleAgent if f > 0 => self.set_focus(0),
            Action::ToggleAgent => {
                let back = self
                    .back
                    .and_then(|id| self.cols.iter().position(|c| c.id == id));
                if let Some(at) = back.or((last > 0).then_some(1)) {
                    self.set_focus(at);
                }
            }
            _ => {}
        }
    }

    /// Closes a column (never the agent's, nor a bare window's last); a closed focus passes to
    /// its left neighbour. A column left alone takes the whole window again.
    pub fn close(&mut self, id: ColId) {
        let Some(at) = self.cols.iter().position(|c| c.id == id) else {
            return;
        };
        if self.is_agent(at) || self.cols.len() == 1 {
            return;
        }
        self.cols.remove(at);
        if self.focus >= at && self.focus > 0 {
            self.focus -= 1;
        }
        if self.cols.len() == 1 {
            self.cols[0].share = 1.0;
        }
    }

    fn set_focus(&mut self, at: usize) {
        if !self.is_agent(self.focus) && at != self.focus {
            self.back = self.cols.get(self.focus).map(|c| c.id);
        }
        if at != self.focus {
            self.prev = self.cols.get(self.focus).map(|c| c.id);
        }
        self.focus = at;
    }

    fn swap(&mut self, a: usize, b: usize) {
        self.cols.swap(a, b);
        self.focus = b;
    }

    fn min(&self) -> f32 {
        if self.is_agent(self.focus) {
            AGENT_MIN
        } else {
            MIN
        }
    }

    /// Whole tenths, so 0.3 + 0.1 is 0.4.
    fn step(&mut self, by: f32) {
        let min = self.min();
        let col = &mut self.cols[self.focus];
        col.max = false;
        col.share = (((col.share + by) * 10.0).round() / 10.0).clamp(min, 1.0);
    }

    fn preset(&mut self) {
        let agent = self.is_agent(self.focus);
        let col = &mut self.cols[self.focus];
        col.max = false;
        let cur = col.share;
        col.share = if agent {
            match AGENT_PRESETS.iter().position(|p| (p - cur).abs() < 0.005) {
                Some(i) => AGENT_PRESETS[(i + 1) % AGENT_PRESETS.len()],
                None => AGENT_PRESETS.into_iter().find(|p| *p < cur).unwrap_or(1.0),
            }
        } else {
            PRESETS
                .into_iter()
                .find(|p| *p > cur + 0.005)
                .unwrap_or(PRESETS[0])
        };
    }
}

#[path = "strip_place.rs"]
mod place;

#[path = "strip_size.rs"]
mod size;

#[path = "strip_beside.rs"]
mod beside;

#[cfg(test)]
#[path = "strip_tests.rs"]
mod tests;
