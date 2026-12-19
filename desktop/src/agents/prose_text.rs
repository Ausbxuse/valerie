//! A text's share of the mouse selection on the selection ground and where it was painted, for
//! the mouse's hit test: a reply's spans (`para_el`), a code line, a bubble's words.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, Bounds, HighlightStyle, IntoElement, ParentElement, Pixels, Point, SharedString,
    Styled, StyledText, TextLayout, canvas, combine_highlights, div,
};

use super::mouse_sel::Selection;
use super::para_el::{self, ParaEl};
use super::prose::Span;
use crate::syntax::Spans;
use crate::theme::Theme;
use crate::theme::decor::note_code;

/// A laid-out text: gpui's own (one look, one pitch) or a paragraph's rows.
pub enum Laid {
    Text(TextLayout),
    Para(para_el::Laid),
}

impl Laid {
    pub fn bounds(&self) -> Bounds<Pixels> {
        match self {
            Laid::Text(t) => t.bounds(),
            Laid::Para(p) => p.bounds(),
        }
    }

    pub fn line_height(&self) -> Pixels {
        match self {
            Laid::Text(t) => t.line_height(),
            Laid::Para(p) => p.line_height(),
        }
    }

    /// The byte under `p`; in a paragraph, `nearest` the boundary closest to it.
    pub fn index(&self, p: Point<Pixels>, nearest: bool) -> usize {
        match self {
            Laid::Text(t) => t.index_for_position(p).unwrap_or_else(|i| i),
            Laid::Para(l) => l.index(p, nearest),
        }
    }

    /// The top left corner of the character at `byte`.
    pub fn position(&self, byte: usize) -> Option<Point<Pixels>> {
        match self {
            Laid::Text(t) => t.position_for_index(byte),
            Laid::Para(p) => p.position(byte),
        }
    }
}

/// A painted piece of a unit (a paragraph, a code line, a cell): where in its unit's text it
/// starts, where its row was as it was painted, and its laid-out text.
pub struct Hit {
    pub row: usize,
    pub unit: usize,
    pub base: usize,
    pub origin: Point<Pixels>,
    pub layout: Laid,
}

pub type Hits = Rc<RefCell<Vec<Hit>>>;

/// What a row's texts need for the mouse selection.
#[derive(Clone, Default)]
pub struct Sel {
    pub row: usize,
    pub sel: Option<Selection>,
    pub hits: Hits,
    /// The press under way moved (or clicked twice): a link under it doesn't open.
    pub dragged: Rc<Cell<bool>>,
    /// The texts are a note's, not a reply's.
    pub note: bool,
    /// Where the row being painted is (`row_mark`).
    pub origin: Rc<Cell<Point<Pixels>>>,
}

/// A piece of unit `unit` (whose text is `total` long), from byte `base`.
#[derive(Clone, Copy)]
pub struct At<'a> {
    pub sel: &'a Sel,
    pub unit: usize,
    pub base: usize,
    pub total: usize,
}

impl At<'_> {
    /// The piece's selected bytes, for a piece `len` long.
    fn picked(&self, len: usize) -> Option<Range<usize>> {
        let r = self.sel.sel?.in_unit(self.sel.row, self.unit, self.total)?;
        let (s, e) = (r.start.max(self.base), r.end.min(self.base + len));
        (s < e).then(|| s - self.base..e - self.base)
    }
}

/// `text` with `highlights` and its share of the selection on the selection ground.
pub fn styled(
    text: String,
    highlights: Vec<(Range<usize>, HighlightStyle)>,
    at: Option<At>,
    theme: &Theme,
) -> StyledText {
    let ground = HighlightStyle {
        background_color: Some(theme.sel),
        ..Default::default()
    };
    let picked = at.and_then(|a| a.picked(text.len())).map(|r| (r, ground));
    let highlights: Vec<_> = combine_highlights(highlights, picked).collect();
    StyledText::new(text).with_highlights(highlights)
}

/// `el` (drawing `layout`) telling the hit test where it was painted.
pub fn marked(el: AnyElement, layout: Laid, at: Option<At>) -> AnyElement {
    let Some(at) = at else {
        return el;
    };
    let (hits, row, unit, base) = (at.sel.hits.clone(), at.sel.row, at.unit, at.base);
    let origin = at.sel.origin.clone();
    // Laid out before this marker: its bounds are this frame's.
    let mark = canvas(
        move |_, _, _| {
            let mut hits = hits.borrow_mut();
            hits.retain(|h| (h.row, h.unit, h.base) != (row, unit, base));
            hits.push(Hit {
                row,
                unit,
                base,
                origin: origin.get(),
                layout,
            });
        },
        |_, _, _, _| {},
    );
    div()
        .relative()
        .child(el)
        .child(mark.absolute().size_0())
        .into_any_element()
}

/// Row `sel.row`'s place as it is painted, ahead of its texts' marks: a row (or a block of it)
/// kept as last drawn paints no marks, and its texts' hits are moved as far as it moved since
/// (`sel_hit::hit`). Drawn afresh, its old hits go first (a kept block, while the thread
/// scrolls, keeps its own).
pub fn row_mark(sel: &Sel) -> AnyElement {
    let (hits, origin, row) = (sel.hits.clone(), sel.origin.clone(), sel.row);
    let mark = move |b: Bounds<Pixels>, _: &mut gpui::Window, _: &mut gpui::App| {
        origin.set(b.origin);
        if !crate::still::moving() {
            hits.borrow_mut().retain(|h| h.row != row);
        }
    };
    canvas(mark, |_, _, _, _| {})
        .absolute()
        .size_0()
        .into_any_element()
}

/// One line of a code block in its colours, a piece of the selection at `at`.
pub fn code_line(text: &str, spans: Option<&Spans>, at: Option<At>, theme: &Theme) -> AnyElement {
    let shown = if text.is_empty() { " " } else { text };
    let runs = spans.filter(|_| !text.is_empty()).cloned();
    let styled = styled(shown.to_owned(), runs.unwrap_or_default(), at, theme);
    let layout = Laid::Text(styled.layout().clone());
    marked(styled.into_any_element(), layout, at)
}

/// The spans as one wrapping text, a piece of the selection at `at`; a formula alone on its line
/// keeps its size when it is wider than the column and pans sideways, as a code block does.
pub fn text_el(spans: &[Span], theme: &Theme, id: &str, at: Option<At>) -> AnyElement {
    let el = para_el(spans, theme, id, at);
    if !lone_math(spans) {
        return el;
    }
    let whole = div().flex_none().whitespace_nowrap().child(el);
    super::code_pan::pan(&format!("math-{id}"), whole).into_any_element()
}

/// The only words of `spans` are one formula.
fn lone_math(spans: &[Span]) -> bool {
    let mut shown = spans.iter().filter(|s| !s.text.trim().is_empty());
    shown.next().is_some_and(|s| s.style.math) && shown.next().is_none()
}

/// The spans as one text wrapping in the width it gets (`text_el` without the pan: a table cell
/// keeps its column's side).
pub fn para_el(spans: &[Span], theme: &Theme, id: &str, at: Option<At>) -> AnyElement {
    let laid = para_el::Laid::default();
    let total = spans.iter().map(|s| s.text.len()).sum();
    let el = ParaEl {
        spans: spans.to_vec(),
        id: SharedString::from(format!("prose-{id}")).into(),
        sel: at.and_then(|a| a.picked(total)),
        dragged: at.map(|a| a.sel.dragged.clone()).unwrap_or_default(),
        laid: laid.clone(),
        colors: ParaEl::colors(theme),
        note: at.filter(|a| a.sel.note).map(|_| note_code(theme)),
    };
    marked(el.into_any_element(), Laid::Para(laid), at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_formula_is_alone_when_nothing_else_is_written() {
        let span = |text: &str, math| {
            let mut s = Span {
                text: text.into(),
                style: Default::default(),
            };
            s.style.math = math;
            s
        };
        let (math, blank, word) = (span("x^2", true), span(" ", false), span("so", false));
        for (spans, want) in [
            (vec![math.clone()], true),
            (vec![blank.clone(), math.clone(), blank.clone()], true),
            (vec![word.clone(), math.clone()], false),
            (vec![math.clone(), blank.clone(), math.clone()], false),
            (vec![word], false),
            (vec![], false),
        ] {
            assert_eq!(lone_math(&spans), want);
        }
    }
}
