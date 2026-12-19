//! The rendered note's caret (iter-864's md caret): nvim's shape over the text at the cursor's drawn character, hollow while the column has no keyboard, smearing as the grid's cursor does when it moves (smear.rs), with the line's leading marks hung before its text and the input method's text at it; the note scrolls (gliding, note_glide.rs) to keep it on screen when it moves.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{
    App, Bounds, IntoElement, Pixels, ScrollHandle, TextAlign, TextRun, Window, canvas, fill,
    outline, point, prelude::*, px, size,
};

use super::caret::At;
use super::live::Spot;
use super::redraw::Shape;
use super::smear::Glide;
use super::waves::{self, Wave};
use crate::agents::prose_text::{Hit, Hits};
use crate::fonts;
use crate::theme::{Theme, size as sz};

/// What the caret is drawn from.
#[derive(Clone)]
pub struct Caret {
    pub spot: Spot,
    pub hung: Option<(usize, String)>,
    /// nvim's cursor: the note follows it when it changes.
    pub at: At,
    pub shape: Shape,
    pub focused: bool,
    /// Lands at once instead of smearing (no keyboard, a key held).
    pub snap: bool,
    pub preedit: String,
    pub waves: Vec<Wave>,
}

/// Where the caret was last drawn (window px), and the cursor the note last scrolled to.
#[derive(Clone, Default)]
pub struct Seen {
    pub rect: Rc<Cell<Option<Bounds<Pixels>>>>,
    followed: Rc<Cell<Option<At>>>,
    /// The caret's smear, in the note column's px (it scrolls with the text).
    glide: Rc<RefCell<Glide>>,
    /// The note's scroll gliding after the caret.
    pub follow: super::note_glide::Follow,
}

impl Caret {
    /// The block the note is to bring into view: the caret's, when it moved since `seen` or the
    /// note still glides to it (rows found taller on the way move it).
    pub fn moved_to(&self, seen: &Seen) -> Option<usize> {
        match self.spot {
            _ if seen.followed.get() == Some(self.at) && !seen.follow.gliding() => None,
            Spot::Text { block, .. } => Some(block),
            Spot::Gap { after } => Some(after.unwrap_or(0)),
        }
    }
}

/// The caret's layer, laid over the note's column (its texts tell their places to `hits` before
/// anything is painted; a code card's ground would hide a caret under it).
pub fn layer(
    caret: Caret,
    hits: Hits,
    seen: Seen,
    scroll: ScrollHandle,
    theme: &Theme,
) -> impl IntoElement + use<> {
    let (ink, theme) = (theme.text, theme.clone());
    let paint = move |bounds: Bounds<Pixels>, _, window: &mut Window, cx: &mut App| {
        let hits = hits.borrow();
        waves::paint(&caret.waves, &hits, bounds, &theme, window);
        if let Some((block, marks)) = &caret.hung {
            hang(&hits, *block, marks, ink, window, cx);
        }
        let cell = cell(&hits, &caret.spot, bounds);
        if let Some(cell) = cell {
            if seen.rect.replace(Some(cell)) != Some(cell) {
                // what hangs by the caret (the menu, a diagnostic's card) is laid out before it
                let view = window.current_view();
                cx.defer(move |cx| cx.notify(view));
            }
            follow(&caret, &seen, cell, &scroll, window, cx);
        }
        // the glide goes on while the caret's row is still past the rows laid out
        if seen.follow.frame(&scroll) {
            crate::asks::frame(window, "editor:live");
        }
        let Some(cell) = cell else {
            return;
        };
        if !caret.preedit.is_empty() {
            return;
        }
        let full = ink.opacity(sz::NOTE_CARET_FADE);
        let bar = |h: Pixels| {
            let at = cell.origin + point(px(0.0), cell.size.height - h);
            Bounds::new(at, size(cell.size.width, h))
        };
        let (shape, colour) = match (caret.focused, caret.shape) {
            (false, _) => (cell, full),
            (true, Shape::Block) => (cell, full),
            (true, Shape::Vertical(_)) => {
                let beam = size(px(sz::EDIT_BEAM), cell.size.height);
                (Bounds::new(cell.origin, beam), ink)
            }
            (true, Shape::Horizontal(p)) => (bar(cell.size.height * (p as f32 / 100.0)), ink),
        };
        let quad = glide(&seen, &caret, shape, bounds.origin, window);
        if let Some(q) = quad {
            return window.paint_path(q, colour);
        }
        window.paint_quad(match caret.focused {
            false => outline(shape, colour, gpui::BorderStyle::default()),
            true => fill(shape, colour),
        });
    };
    canvas(|_, _, _| {}, paint).absolute().inset_0()
}

/// The caret's smear toward `shape` this frame (the column's origin at `o`): its quad while it
/// travels, with the next frame asked for; none at rest.
fn glide(
    seen: &Seen,
    caret: &Caret,
    shape: Bounds<Pixels>,
    o: gpui::Point<Pixels>,
    window: &mut Window,
) -> Option<gpui::Path<Pixels>> {
    let (x, y) = (f32::from(shape.left() - o.x), f32::from(shape.top() - o.y));
    let (w, h) = (f32::from(shape.size.width), f32::from(shape.size.height));
    let row = (y.max(0.0) / sz::REPLY_LINE()).round() as usize;
    let mut g = seen.glide.borrow_mut();
    let snap = caret.snap || !caret.focused;
    if g.frame([x, y, w, h], (row, caret.at.1), snap) {
        crate::asks::frame(window, "editor:live2");
    }
    let q = g.quad()?;
    let p = |i: usize| o + point(px(q[i].0), px(q[i].1));
    let mut path = gpui::Path::new(p(0));
    for i in [1, 2, 3, 0] {
        path.line_to(p(i));
    }
    Some(path)
}

pub fn piece(hits: &[Hit], block: usize, off: usize) -> Option<&Hit> {
    let own = hits.iter().filter(|h| h.unit == block && h.base <= off);
    own.max_by_key(|h| h.base)
}

/// The caret's cell.
fn cell(hits: &[Hit], spot: &Spot, column: Bounds<Pixels>) -> Option<Bounds<Pixels>> {
    let space = px(sz::REPLY_FONT() * 0.5);
    let (block, off, back) = match spot {
        Spot::Gap { after } => return Some(gap(hits, *after, column, space)),
        Spot::Text { block, off, back } => (*block, *off, *back),
    };
    let h = piece(hits, block, off)?;
    let at = h.layout.position(off - h.base)?;
    let line = h.layout.line_height();
    // the next drawn place on the same row is the character's other side
    let next = (1..=4).filter_map(|n| h.layout.position(off - h.base + n));
    let wide = next
        .filter(|p| p.y == at.y)
        .map(|p| p.x - at.x)
        .find(|w| *w > px(0.5));
    let tall = line * sz::NOTE_CARET;
    let left = space * back as f32 * sz::MARK_SIZE + px(hang_gap(back));
    let corner = point(at.x - left, at.y + (line - tall) / 2.0);
    Some(Bounds::new(corner, size(wide.unwrap_or(space), tall)))
}

fn hang_gap(back: usize) -> f32 {
    if back > 0 { sz::EDIT_BEAM } else { 0.0 }
}

/// The caret on a blank line: between the texts either side, reaching into their leading.
fn gap(hits: &[Hit], after: Option<usize>, column: Bounds<Pixels>, w: Pixels) -> Bounds<Pixels> {
    let above = hits.iter().filter(|h| after.is_some_and(|a| h.unit <= a));
    let above = above.map(|h| h.layout.bounds().bottom());
    let below = hits.iter().filter(|h| after.is_none_or(|a| h.unit > a));
    let below = below.map(|h| h.layout.bounds().top());
    let line = px(sz::REPLY_LINE());
    let top = above.fold(column.top(), Pixels::max);
    let foot = below.fold(Pixels::MAX, Pixels::min);
    let foot = if foot == Pixels::MAX {
        top + line * 1.5
    } else {
        foot
    };
    let tall = (foot - top + line * 0.5).clamp(line * 0.4, line * sz::NOTE_CARET);
    let x = column.left() + px(sz::COLUMN_GUTTER());
    Bounds::new(point(x, (top + foot - tall) / 2.0), size(w, tall))
}

/// The line's leading marks, small and faint, ending at the block's text.
fn hang(
    hits: &[Hit],
    block: usize,
    marks: &str,
    ink: gpui::Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let Some(h) = piece(hits, block, 0) else {
        return;
    };
    let Some(at) = h.layout.position(0) else {
        return;
    };
    let run = text_run(marks.len(), ink.opacity(sz::MARK_FADE));
    let font = px(sz::REPLY_FONT() * sz::MARK_SIZE);
    let text = window
        .text_system()
        .shape_line(marks.to_owned().into(), font, &[run], None);
    let x = at.x - text.width - px(sz::REPLY_FONT() * 0.5);
    let lh = h.layout.line_height();
    let _ = text.paint(point(x, at.y), lh, TextAlign::Left, None, window, cx);
}

fn text_run(len: usize, color: gpui::Hsla) -> TextRun {
    TextRun {
        len,
        font: gpui::font(fonts::SANS),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// The text being composed, laid over the note's at the caret, underlined.
pub fn preedit(text: String, seen: &Seen, theme: &Theme) -> impl IntoElement + use<> {
    let (rect, ink, ground) = (seen.rect.clone(), theme.text, theme.page);
    let paint = move |_, _, window: &mut Window, cx: &mut App| {
        let Some(cell) = rect.get() else { return };
        let mut run = text_run(text.len(), ink);
        run.underline = Some(gpui::UnderlineStyle {
            thickness: px(1.0),
            color: Some(ink),
            wavy: false,
        });
        let font = px(sz::REPLY_FONT());
        let ts = window.text_system();
        let line = ts.shape_line(text.clone().into(), font, &[run], None);
        let (at, tall) = (cell.origin, cell.size.height);
        window.paint_quad(fill(Bounds::new(at, size(line.width, tall)), ground));
        let _ = line.paint(at, tall, TextAlign::Left, None, window, cx);
    };
    canvas(|_, _, _| {}, paint).absolute().size_0()
}

/// Scrolls the note so a moved caret stays two lines inside it, also when what it glides over
/// turns out taller than guessed.
fn follow(
    caret: &Caret,
    seen: &Seen,
    cell: Bounds<Pixels>,
    scroll: &ScrollHandle,
    window: &Window,
    cx: &mut App,
) {
    // while it glides the caret is measured again each frame: rows laid out or a picture read
    // on the way move it after the glide set off
    let again = seen.follow.gliding();
    if seen.followed.replace(Some(caret.at)) == Some(caret.at) && !again {
        return;
    }
    let view = scroll.bounds();
    let margin = px(2.0 * sz::REPLY_LINE()).min(view.size.height / 4.0);
    let up = view.top() + margin - cell.top();
    let down = cell.bottom() + margin - view.bottom();
    let by = if up > px(0.0) {
        up
    } else if down > px(0.0) {
        -down
    } else {
        return;
    };
    let was = scroll.offset();
    let y = (was.y + by).clamp(-scroll.max_offset().y, px(0.0));
    if y != was.y {
        seen.follow.to(scroll, y, caret.snap);
        let view = window.current_view();
        cx.defer(move |cx| cx.notify(view));
    }
}
