//! A PDF as its viewer holds it, without I/O: pages stacked in a reading column, where the view
//! is in them, zoom and rotation, and the search's hits; commands move it and say what to fetch.

use super::keys::Cmd;
use super::layout::{Layout, Rotation};
use crate::theme::size::cp;

/// The reading column: a Letter page's 612 pt at this width sets 10 pt type at the prose size.
#[allow(non_snake_case)]
fn COLUMN_W() -> f32 {
    cp(720.0)
}
/// The ground between two pages, so one page's margin never runs into the next.
#[allow(non_snake_case)]
fn GAP() -> f32 {
    cp(8.0)
}
/// One `j` / `k` or `h` / `l` step, logical px.
#[allow(non_snake_case)]
fn STEP() -> f32 {
    cp(60.0)
}
/// The line a page counts as current at: a third of the way down the view.
const READING_LINE: f32 = 0.35;

/// One hit of a search: its page, and the boxes it covers there as fractions of the unturned
/// page, `[left, top, right, bottom]` from its top left.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub boxes: Vec<[f32; 4]>,
}

/// A hit's box as fractions of the page turned by `rot` (clockwise).
pub fn turned_box([l, t, r, b]: [f32; 4], rot: Rotation) -> [f32; 4] {
    match rot.0 % 360 {
        90 => [1.0 - b, l, 1.0 - t, r],
        180 => [1.0 - r, 1.0 - b, 1.0 - l, 1.0 - t],
        270 => [t, 1.0 - r, b, 1.0 - l],
        _ => [l, t, r, b],
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Search {
    pub query: String,
    /// The hits, in reading order.
    pub hits: Vec<Hit>,
    /// The hit the view went to last.
    pub cur: Option<usize>,
}

/// What a command needs from outside.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    None,
    /// Find `query`'s hits, then call [`Pdf::found`].
    Find {
        query: String,
        backward: bool,
    },
    /// Read the file again (it changed), then call [`Pdf::reloaded`].
    Reload,
}

#[derive(Clone, Debug)]
pub struct Pdf {
    pages: Vec<(f32, f32)>,
    pub lay: Layout,
    zoom: f32,
    pub rot: Rotation,
    /// The view's top in the stack, logical px.
    pub y: f32,
    /// The pan from centred, logical px.
    pub x: f32,
    view: (f32, f32),
    pub search: Option<Search>,
}

impl Pdf {
    /// `pages` in points, as shown (each page's own /Rotate applied).
    pub fn new(pages: Vec<(f32, f32)>) -> Pdf {
        Pdf {
            pages,
            lay: Layout::default(),
            zoom: 1.0,
            rot: Rotation::default(),
            y: 0.0,
            x: 0.0,
            view: (0.0, 0.0),
            search: None,
        }
    }

    /// The view's size; a new one lays the pages out again, keeping the place.
    pub fn set_view(&mut self, view: (f32, f32)) {
        if view != self.view {
            self.view = view;
            self.relayout();
        }
    }

    /// The file was read again: its pages, the place kept.
    pub fn reloaded(&mut self, pages: Vec<(f32, f32)>) {
        self.pages = pages;
        self.relayout();
    }

    pub fn view(&self) -> (f32, f32) {
        self.view
    }

    /// The page at the reading line.
    pub fn page(&self) -> usize {
        self.lay.page_at(self.y + self.view.1 * READING_LINE)
    }

    /// The pages' left edge in the view.
    pub fn left(&self) -> f32 {
        (self.view.0 - self.lay.width) / 2.0 - self.x
    }

    /// `3/12`, and the search's place in its hits.
    pub fn label(&self) -> String {
        let at = format!("{}/{}", self.page() + 1, self.pages.len());
        match &self.search {
            Some(s) if s.hits.is_empty() => format!("{at} · no “{}”", s.query),
            Some(s) => {
                let n = s.cur.map_or(0, |c| c + 1);
                format!("{at} · “{}” {n}/{}", s.query, s.hits.len())
            }
            None => at,
        }
    }

    pub fn apply(&mut self, cmd: &Cmd) -> Effect {
        let vh = self.view.1;
        match cmd {
            Cmd::Scroll(n) => self.scroll_to(self.y + n * STEP()),
            Cmd::Screen(n) => self.scroll_to(self.y + n * vh),
            Cmd::Pan(dx, _) => self.pan_to(self.x + dx * STEP()),
            Cmd::Page(n) => self.go_page(self.page() as i64 + i64::from(*n)),
            Cmd::Goto(n) => self.go_page(i64::from(*n) - 1),
            Cmd::Top => self.scroll_to(0.0),
            Cmd::PageTop => self.go_page(self.page() as i64),
            Cmd::PageBottom => {
                let i = self.page();
                self.scroll_to(self.lay.tops[i] + self.lay.heights[i] - vh);
            }
            Cmd::Bottom => self.scroll_to(f32::MAX),
            Cmd::Zoom(f) => self.zoom_to(self.zoom * f),
            Cmd::ZoomFit => self.zoom_to(1.0),
            Cmd::Rotate => {
                self.rot = self.rot.turned();
                self.relayout();
            }
            Cmd::Search(query, backward) => {
                return Effect::Find {
                    query: query.clone(),
                    backward: *backward,
                };
            }
            Cmd::SearchNext(backward) => self.next_hit(*backward),
            Cmd::Clear => self.search = None,
            Cmd::Reload => return Effect::Reload,
            _ => {}
        }
        Effect::None
    }

    /// A wheel or touchpad move, logical px (gpui's sign: up is positive).
    pub fn wheel(&mut self, dx: f32, dy: f32) {
        self.scroll_to(self.y - dy);
        self.pan_to(self.x - dx);
    }

    /// The hits of a search came back: the view goes to the first one from the current page
    /// on (backward: the last one up to it).
    pub fn found(&mut self, query: String, hits: Vec<Hit>, backward: bool) {
        let here = self.page();
        let cur = if backward {
            hits.iter()
                .rposition(|h| h.page <= here)
                .or(hits.len().checked_sub(1))
        } else {
            hits.iter()
                .position(|h| h.page >= here)
                .or((!hits.is_empty()).then_some(0))
        };
        if let Some(c) = cur {
            self.go_page(hits[c].page as i64);
        }
        self.search = Some(Search { query, hits, cur });
    }

    fn next_hit(&mut self, backward: bool) {
        let Some(s) = self.search.as_mut().filter(|s| !s.hits.is_empty()) else {
            return;
        };
        let n = s.hits.len();
        let c = match (s.cur, backward) {
            (Some(c), false) => (c + 1) % n,
            (Some(c), true) => (c + n - 1) % n,
            (None, _) => 0,
        };
        s.cur = Some(c);
        let page = s.hits[c].page;
        self.go_page(page as i64);
    }

    fn relayout(&mut self) {
        let anchor = (!self.lay.tops.is_empty()).then(|| self.lay.anchor(self.y));
        let column = COLUMN_W().min(self.view.0).max(100.0);
        self.lay = Layout::new(&self.pages, column, self.zoom, self.rot, GAP());
        let y = anchor.map_or(self.y, |a| self.lay.at_anchor(a));
        self.scroll_to(y);
        self.pan_to(self.x);
    }

    fn zoom_to(&mut self, zoom: f32) {
        self.zoom = zoom.clamp(0.25, 8.0);
        self.relayout();
    }

    fn go_page(&mut self, page: i64) {
        let last = self.lay.tops.len().saturating_sub(1) as i64;
        let top = self.lay.tops.get(page.clamp(0, last.max(0)) as usize);
        self.scroll_to(top.copied().unwrap_or(0.0));
    }

    pub fn scroll_to(&mut self, y: f32) {
        let max = (self.lay.total - self.view.1).max(0.0);
        self.y = y.clamp(0.0, max);
    }

    fn pan_to(&mut self, x: f32) {
        let limit = ((self.lay.width - self.view.0) / 2.0).max(0.0);
        self.x = x.clamp(-limit, limit);
    }
}

#[cfg(test)]
#[path = "pdf_tests.rs"]
mod tests;
