//! A note's rows laid out only where they show (iter-864's dirty-line layout): every other row is its last height, or a guess from its source lines, and the note keeps its place when a guess was wrong. A caret moved out of sight brings its row in view in the same frame, the last rows of the way gliding.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, ScrollHandle, Style, Window, point, px,
    relative, size,
};

use super::live::Read;
use super::scroll_glide::FAR_LINES;
use crate::agents::prose_el::note_el::Note;
use crate::theme::size::{NOTE_PAD_Y, REPLY_LINE, scale};

/// Rows this far past the view are laid out too: `gj` at its edge finds the next text.
const OVER: f32 = 120.0;

/// Each row's height as last laid out, or guessed.
#[derive(Clone, Default)]
pub struct Heights(Rc<RefCell<Known>>);

#[derive(Default)]
struct Known {
    read: Rc<Read>,
    /// The width and scales the heights are for.
    at: [u32; 3],
    rows: Vec<f32>,
}

impl Known {
    /// Heights for `read`'s rows: those of the rows it shares with the text before it are kept.
    fn follow(&mut self, read: &Rc<Read>, at: [u32; 3], width: f32) {
        if Rc::ptr_eq(&self.read, read) && self.at == at {
            return;
        }
        let guess = |r: &(usize, usize)| read.guess(*r, width);
        let (was, now) = (&self.read, read);
        let same =
            |a: &(usize, usize), b: &(usize, usize)| was.blocks[a.0..a.1] == now.blocks[b.0..b.1];
        let pairs = was.rows.iter().zip(now.rows.iter());
        let head = pairs.take_while(|(a, b)| same(a, b)).count();
        let left = was.rows.len().min(now.rows.len()) - head;
        let pairs = was.rows.iter().rev().zip(now.rows.iter().rev()).take(left);
        let tail = pairs.take_while(|(a, b)| same(a, b)).count();
        let mut rows = self.rows[..head].to_vec();
        rows.extend(now.rows[head..now.rows.len() - tail].iter().map(guess));
        rows.extend_from_slice(&self.rows[self.rows.len() - tail..]);
        (self.read, self.at, self.rows) = (read.clone(), at, rows);
    }
}

/// The note as an element. `to`: the block a moved caret is in, brought into view.
pub struct NoteRows {
    pub note: Note,
    pub read: Rc<Read>,
    pub heights: Heights,
    pub scroll: ScrollHandle,
    pub to: Option<usize>,
    /// The note's glide: a jump to `to` glides its last rows on it (none: it lands at once).
    pub glide: Option<super::note_glide::Follow>,
}

/// A row laid out and its top, from the note's.
type Placed = (AnyElement, f32);

/// The part of the note in view, and how far what is drawn moves for it (px from its top).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    view: (f32, f32),
    anchor: usize,
    shift: f32,
}

/// Where the view goes: `to`'s row brought in when it is wholly out of it, else it stays.
fn place(tops: &[f32], view: (f32, f32), to: Option<usize>) -> Place {
    let tall = view.1 - view.0;
    let margin = (2.0 * REPLY_LINE()).min(tall / 4.0);
    let out = to.filter(|&r| tops[r + 1] <= view.0 || tops[r] >= view.1);
    if let Some(r) = out {
        let top = match tops[r] >= view.1 {
            true => tops[r + 1] + margin - tall,
            false => tops[r] - margin,
        };
        let top = top.max(-NOTE_PAD_Y());
        return Place {
            view: (top, top + tall),
            anchor: r,
            shift: view.0 - top,
        };
    }
    let rows = tops.len() - 1;
    let first = tops[1..].partition_point(|foot| *foot <= view.0);
    Place {
        view,
        anchor: first.min(rows.saturating_sub(1)),
        shift: 0.0,
    }
}

impl NoteRows {
    /// The rows in view laid out from the anchor both ways, their heights kept; how much taller
    /// those above the anchor are than they were.
    fn lay(
        &self,
        at: Place,
        (tops, width): (&[f32], Pixels),
        window: &mut Window,
        cx: &mut App,
    ) -> (Vec<Placed>, f32) {
        let mut known = self.heights.0.borrow_mut();
        let room = size(width.into(), AvailableSpace::MaxContent);
        let mut lay = |i: usize| {
            let row = self.read.rows[i];
            let mut el = self.note.row(row);
            let tall = el.layout_as_root(room, window, cx).height / px(1.0);
            let tall = self.note.exact(row, tall);
            (el, tall, std::mem::replace(&mut known.rows[i], tall))
        };
        let mut out = Vec::new();
        let mut y = tops[at.anchor];
        for i in at.anchor..self.read.rows.len() {
            if y >= at.view.1 + OVER && i > at.anchor {
                break;
            }
            let (el, tall, _) = lay(i);
            out.push((el, y));
            y += tall;
        }
        let (mut y, mut grown) = (tops[at.anchor], 0.0);
        for i in (0..at.anchor).rev() {
            if y <= at.view.0 - OVER {
                break;
            }
            let (el, tall, was) = lay(i);
            y -= tall;
            grown += tall - was;
            out.push((el, y));
        }
        (out, grown)
    }
}

impl IntoElement for NoteRows {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for NoteRows {
    type RequestLayoutState = ();
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let width = super::preview::column(&self.scroll);
        let at = [width, scale(), window.scale_factor()].map(f32::to_bits);
        let mut known = self.heights.0.borrow_mut();
        known.follow(&self.read, at, width);
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = px(known.rows.iter().sum()).into();
        style.flex_shrink = 0.0;
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        self.note.sel.hits.borrow_mut().clear();
        if self.read.rows.is_empty() {
            return Vec::new();
        }
        let mut tops = vec![0.0];
        for tall in &self.heights.0.borrow().rows {
            tops.push(tops[tops.len() - 1] + tall);
        }
        let total = tops[tops.len() - 1];
        let shown = window.content_mask().bounds;
        let from = (shown.top() - bounds.top()) / px(1.0);
        let view = (from, from + shown.size.height / px(1.0));
        let to = self.to.map(|b| self.read.row_of(b));
        let jump = place(&tops, view, to);
        // a jump within a screen glides all the way, its rows laid out as they come in
        let screen = view.1 - view.0;
        let near = self.glide.as_ref();
        let near = near.filter(|_| jump.shift != 0.0 && jump.shift.abs() <= screen);
        let at = near.map_or(jump, |_| place(&tops, view, None));
        let (rows, grown) = self.lay(at, (&tops, bounds.size.width), window, cx);
        let now: f32 = self.heights.0.borrow().rows.iter().sum();
        // the place stays where it was as heights above it changed, but never past the ends
        let was = self.scroll.offset();
        let tall = now + NOTE_PAD_Y() * 5.0;
        let least = (shown.size.height / px(1.0) - tall).min(0.0);
        let wish = was.y / px(1.0) + at.shift - grown;
        let off = wish.clamp(least, 0.0);
        if let Some(g) = near {
            let end = (was.y / px(1.0) + jump.shift).clamp(least, 0.0);
            g.to(&self.scroll, px(end), false);
        }
        // a farther jump is drawn from at most the grid's FAR_LINES short of its end, gliding the rest
        let far = (FAR_LINES as f32 * REPLY_LINE()).min(OVER);
        let glide = self.glide.as_ref().filter(|_| at.shift != 0.0);
        let from = glide.map_or(off, |_| off - (off - was.y / px(1.0)).clamp(-far, far));
        if (from - was.y / px(1.0)).abs() > 0.01 || (now - total).abs() > 0.5 {
            if let Some(g) = &self.glide {
                g.shift(from - was.y / px(1.0));
            }
            self.scroll.set_offset(point(was.x, px(from)));
            let view = window.current_view();
            cx.defer(move |cx| cx.notify(view));
        }
        if let Some(g) = glide.filter(|_| from != off) {
            g.to(&self.scroll, px(off), false);
        }
        let shift = at.shift + from - wish;
        let unit = window.scale_factor();
        let mut drawn = Vec::with_capacity(rows.len());
        for (mut el, y) in rows {
            let y = bounds.top() / px(1.0) + y + shift;
            let y = px((y * unit).round() / unit);
            el.prepaint_at(point(bounds.left(), y), window, cx);
            drawn.push(el);
        }
        drawn
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        rows: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for el in rows {
            el.paint(window, cx);
        }
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(md: &str) -> Rc<Read> {
        let lines: Vec<String> = md.lines().map(String::from).collect();
        Rc::new(Read::of(&lines, None))
    }

    #[test]
    fn an_edit_keeps_the_heights_around_it() {
        let mut k = Known::default();
        k.follow(&read("a\n\nb\n\nc\n\nd"), [1; 3], 600.0);
        k.rows = vec![10.0, 20.0, 30.0, 40.0];
        k.follow(&read("a\n\nnew\n\nand newer\n\nc\n\nd"), [1; 3], 600.0);
        assert_eq!(k.rows.len(), 5);
        assert_eq!((k.rows[0], &k.rows[3..]), (10.0, &[30.0, 40.0][..]));
    }

    #[test]
    fn a_caret_out_of_sight_brings_its_row_in() {
        let tops: Vec<f32> = (0..=100).map(|i| i as f32 * 20.0).collect();
        let stay = place(&tops, (200.0, 600.0), Some(15));
        assert_eq!((stay.anchor, stay.shift), (10, 0.0));
        let down = place(&tops, (200.0, 600.0), Some(80));
        assert_eq!(down.anchor, 80);
        assert!(down.view.0 < 1600.0 && down.view.1 > 1620.0, "{down:?}");
        let up = place(&tops, (1200.0, 1600.0), Some(0));
        assert_eq!(
            (up.anchor, up.view.0),
            (0, (-2.0 * REPLY_LINE()).max(-NOTE_PAD_Y()))
        );
    }
}
