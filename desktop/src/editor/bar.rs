//! The grid's scrollbar as state (no gpui): each window's view of its buffer (`win_viewport`) and the track's geometry, shared by the paint and the mouse so a press hits what was drawn with the git and warning ticks (iter-864's decor `Scroll`).

use std::collections::BTreeMap;

use rmpv::Value;

use super::decor::{Decor, HunkKind};
use super::redraw::u;

/// Space between the track's ends and the thumb's travel, and the thumb's shortest height.
pub const INSET: f32 = 3.0;
const MIN_THUMB: f32 = 16.0;
/// A warning tick's height, and how near a press finds a tick.
const DIAG_H: f32 = 4.0;
const REACH: f32 = 4.0;

/// What one window shows of its buffer: lines are 0-based, `bot` one past the last shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Viewport {
    pub win: i64,
    pub top: usize,
    pub bot: usize,
    pub cursor: usize,
    pub lines: usize,
}

/// Every window's viewport by grid.
#[derive(Clone, Debug, Default)]
pub struct Views(pub BTreeMap<u64, Viewport>);

impl Views {
    /// `win_viewport [grid, win, topline, botline, curline, curcol, line_count, …]`; false
    /// for any other event (a closed window's entry goes with it).
    pub fn event(&mut self, name: &str, a: &[Value]) -> bool {
        let g = u(a, 0) as u64;
        match name {
            "win_viewport" => {
                let win = a.get(1).and_then(ext_id).unwrap_or(0);
                let (top, bot, cursor) = (u(a, 2), u(a, 3), u(a, 4));
                let lines = a.get(6).map_or(bot, |_| u(a, 6));
                let v = Viewport {
                    win,
                    top,
                    bot,
                    cursor,
                    lines,
                };
                self.0.insert(g, v);
                true
            }
            "win_close" | "grid_destroy" => {
                self.0.remove(&g);
                false
            }
            _ => false,
        }
    }
}

/// A window handle: msgpack ext data holding the id.
fn ext_id(v: &Value) -> Option<i64> {
    match v {
        Value::Ext(_, data) => rmpv::decode::read_value(&mut &data[..]).ok()?.as_i64(),
        v => v.as_i64(),
    }
}

/// A mark on the track: a change's kind, or a diagnostic's severity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Git(HunkKind),
    Diag(u8),
}

/// The ticks of a window's decorations: (first line, last line, what), 1-based.
pub fn ticks(d: &Decor) -> Vec<(i64, i64, Tick)> {
    let git = d.hunks.iter().map(|h| {
        let first = h.start.max(1);
        (first, first + (h.count - 1).max(0), Tick::Git(h.kind))
    });
    // errors and warnings, the errors painted last
    let mut diags: Vec<_> = d.diags.iter().filter(|d| d.sev <= 2).collect();
    diags.sort_by_key(|d| std::cmp::Reverse(d.sev));
    let diags = diags.iter().map(|d| (d.lnum, d.lnum, Tick::Diag(d.sev)));
    git.chain(diags).collect()
}

/// What a press on the track lands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Thumb,
    /// A tick: to this line.
    Tick(i64),
    /// Bare track: the thumb centred on the press, this topline (1-based).
    Track(i64),
}

/// The track of a window `h` rows high, `eh` px tall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scroll {
    /// Lines the bar stands for: the buffer and a page of scroll-past.
    total: f32,
    /// The topline - 1.
    pub top: f32,
    visible: f32,
    cursor: f32,
    eh: f32,
}

impl Scroll {
    pub fn new(v: &Viewport, rows: usize, eh: f32) -> Scroll {
        let visible = rows.max(1) as f32;
        Scroll {
            total: (v.lines.max(1) as f32 + visible - 1.0).max(visible),
            top: v.top as f32,
            visible,
            cursor: v.cursor as f32 + 1.0,
            eh,
        }
    }

    /// The track's height.
    pub fn height(&self) -> f32 {
        self.eh
    }

    /// The thumb's (top, height) down the track.
    pub fn thumb(&self) -> (f32, f32) {
        let share = (self.top / self.max_top()).clamp(0.0, 1.0);
        (INSET + self.travel() * share, self.thumb_h())
    }

    fn thumb_h(&self) -> f32 {
        let room = (self.eh - 2.0 * INSET).max(MIN_THUMB);
        // A file that fits the page fills the track (the range past its end is only nvim's).
        if self.total - self.visible + 1.0 <= self.visible {
            return room;
        }
        (self.eh * self.visible / self.total).clamp(MIN_THUMB, room)
    }

    fn travel(&self) -> f32 {
        (self.eh - 2.0 * INSET - self.thumb_h()).max(1.0)
    }

    fn max_top(&self) -> f32 {
        (self.total - self.visible).max(1.0)
    }

    fn topline(&self, top: f32) -> i64 {
        top.clamp(0.0, self.max_top()).round() as i64 + 1
    }

    /// The cursor line's mark down the track.
    pub fn cursor_y(&self) -> f32 {
        self.y_of(self.cursor)
    }

    fn y_of(&self, line: f32) -> f32 {
        INSET + (line - 0.5) / self.total * (self.eh - 2.0 * INSET)
    }

    /// A tick's (top, height) down the track.
    pub fn tick(&self, (first, last, t): (i64, i64, Tick)) -> (f32, f32) {
        let h = match t {
            Tick::Git(_) => ((last - first + 1) as f32 * self.eh / self.total).max(2.0),
            Tick::Diag(_) => DIAG_H,
        };
        (self.y_of(first as f32), h)
    }

    /// The line of the nearest tick within reach of `y`, errors over warnings over changes.
    fn tick_at(&self, y: f32, ticks: &[(i64, i64, Tick)]) -> Option<i64> {
        let near = ticks.iter().filter_map(|&t| {
            let (top, h) = self.tick(t);
            let off = (top - y).max(y - top - h).max(0.0);
            let rank = match t.2 {
                Tick::Diag(sev) => sev,
                Tick::Git(_) => 9,
            };
            (off <= REACH).then_some((rank, off, t.0))
        });
        let by = |a: &(u8, f32, i64), b: &(u8, f32, i64)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
        near.min_by(by).map(|t| t.2)
    }

    /// The topline after the thumb was dragged `dy` px from where it was at `top0`.
    pub fn drag_top(&self, top0: f32, dy: f32) -> i64 {
        self.topline(top0 + dy / self.travel() * self.max_top())
    }

    /// What a press at `y` lands on: the thumb, a tick, else the track (the thumb centred
    /// there).
    pub fn hit(&self, y: f32, ticks: &[(i64, i64, Tick)]) -> Hit {
        let (ty, th) = self.thumb();
        if (ty..=ty + th).contains(&y) {
            return Hit::Thumb;
        }
        if let Some(line) = self.tick_at(y, ticks) {
            return Hit::Tick(line);
        }
        let at = (y - th / 2.0 - INSET) / self.travel() * self.max_top();
        Hit::Track(self.topline(at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(top: usize) -> Scroll {
        let v = Viewport {
            top,
            lines: 1000,
            ..Default::default()
        };
        Scroll::new(&v, 40, 400.0)
    }

    #[test]
    fn the_thumb_stands_for_the_page_and_travels_with_the_topline() {
        let (y, h) = bar(0).thumb();
        assert_eq!((y, h), (INSET, MIN_THUMB));
        let (y, h2) = bar(999).thumb();
        assert!((y + h2 - (400.0 - INSET)).abs() < 0.01);
        let short = Scroll::new(
            &Viewport {
                lines: 5,
                ..Default::default()
            },
            40,
            400.0,
        );
        assert_eq!(short.thumb().1, 400.0 - 2.0 * INSET);
    }

    #[test]
    fn dragging_moves_the_topline_by_the_travel() {
        let sc = bar(0);
        let travel = 400.0 - 2.0 * INSET - sc.thumb().1;
        assert_eq!(sc.drag_top(0.0, travel), 1000);
        assert_eq!(sc.drag_top(0.0, travel / 2.0), 501);
        assert_eq!(sc.drag_top(0.0, -50.0), 1);
    }

    #[test]
    fn a_press_on_the_thumb_holds_it_and_on_the_track_centres_it() {
        let sc = bar(0);
        assert_eq!(sc.hit(5.0, &[]), Hit::Thumb);
        assert_eq!(sc.hit(400.0, &[]), Hit::Track(1000));
    }

    #[test]
    fn reads_win_viewport() {
        let mut views = Views::default();
        let a: Vec<Value> = [2, 1000, 10, 50, 12, 0, 300, 0]
            .into_iter()
            .map(Value::from)
            .collect();
        assert!(views.event("win_viewport", &a));
        let v = views.0[&2];
        assert_eq!(
            (v.win, v.top, v.bot, v.cursor, v.lines),
            (1000, 10, 50, 12, 300)
        );
        assert!(!views.event("win_close", &[Value::from(2)]));
        assert!(views.0.is_empty());
    }

    #[test]
    fn a_press_near_a_tick_goes_to_its_line_errors_first() {
        let sc = bar(0);
        let git = (500, 520, Tick::Git(HunkKind::Add));
        let y = sc.tick(git).0;
        assert_eq!(sc.hit(y - 2.0, &[git]), Hit::Tick(500));
        let error = (498, 498, Tick::Diag(1));
        assert_eq!(sc.hit(y, &[git, error]), Hit::Tick(498));
        assert!(matches!(sc.hit(y + 60.0, &[git, error]), Hit::Track(_)));
        assert!(sc.tick(git).1 > sc.tick((1, 1, git.2)).1);
    }
}
