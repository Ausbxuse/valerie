//! The element a paragraph is: its spans measured in the style around it, wrapped to the width
//! it gets (`para`), and painted on each row's baseline: inline code smaller on a round tint,
//! formulas as pictures, the selection, links (a hand, underlined under the pointer, opened on a
//! click but not at the end of a drag).

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, Corners, CursorStyle, Element, ElementId, Font, FontStyle,
    FontWeight, GlobalElementId, Hitbox, HitboxBehavior, Hsla, InspectorElementId, IntoElement,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point,
    StrikethroughStyle, TextAlign, TextRun, WhiteSpace, Window, fill, point, px, size,
};

use super::para::{Band, Rows, Seat, baseline};
use super::para_wrap::{Frag, Piece};
use super::prose::Span;
use super::prose_el::fig_el::{self, Math};
use crate::theme::Theme;
use crate::theme::size::{CHIP_RADIUS, CODE_CHIP, INLINE_CODE, MARK_FADE, MARK_SIZE, NOTE_CHIP};

/// A paragraph's rows and where they were painted, for the hit test.
#[derive(Clone, Default)]
pub struct Laid(Rc<RefCell<Place>>);

#[derive(Default)]
struct Place {
    rows: Rows,
    /// The width `rows` are wrapped to.
    width: Option<f32>,
    bounds: Bounds<Pixels>,
    lh: f32,
}

impl Laid {
    pub fn bounds(&self) -> Bounds<Pixels> {
        self.0.borrow().bounds
    }

    pub fn line_height(&self) -> Pixels {
        px(self.0.borrow().lh)
    }

    pub fn index(&self, p: Point<Pixels>, nearest: bool) -> usize {
        let s = self.0.borrow();
        let d = p - s.bounds.origin;
        s.rows.index_at(d.x.into(), d.y.into(), nearest)
    }

    pub fn position(&self, byte: usize) -> Option<Point<Pixels>> {
        let s = self.0.borrow();
        let (x, y) = s.rows.place(byte)?;
        Some(s.bounds.origin + point(px(x), px(y)))
    }
}

/// A span's look in the style around it.
pub struct Look {
    font: Font,
    size: f32,
    color: Hsla,
    strike: bool,
    link: Option<String>,
    math: Option<Math>,
}

pub struct ParaEl {
    pub spans: Vec<Span>,
    pub id: ElementId,
    pub sel: Option<Range<usize>>,
    pub dragged: Rc<Cell<bool>>,
    pub laid: Laid,
    /// Accent, inline code's tint, the selection's ground.
    pub colors: [Hsla; 3],
    /// In a note: inline code on a chip close about its letters, in code's ink.
    pub note: Option<Hsla>,
}

impl ParaEl {
    pub fn colors(theme: &Theme) -> [Hsla; 3] {
        [theme.accent, theme.code_span, theme.sel]
    }

    fn look(&self, span: &Span, window: &mut Window, cx: &mut App) -> Look {
        let around = window.text_style();
        let em = f32::from(around.font_size.to_pixels(window.rem_size()));
        let st = &span.style;
        let accent = st.foot || st.link.is_some();
        let color = match (accent, st.mark) {
            (_, true) => around.color.opacity(MARK_FADE),
            (true, _) => self.colors[0],
            _ if st.code => self.note.unwrap_or(around.color),
            _ => around.color,
        };
        let math = st
            .math
            .then(|| fig_el::math(&span.text, (color, em), window, cx));
        let math = math.flatten();
        // a formula not ready, or that doesn't render, is its TeX as code
        let code = st.code || st.math && math.is_none();
        let mut font = around.font();
        if st.bold || st.foot {
            font.weight = FontWeight(font.weight.0.max(FontWeight::SEMIBOLD.0));
        }
        if code {
            // read as typed: no ligatures
            let mono = crate::term::paint::face(false, false);
            (font.family, font.features) = (mono.family, mono.features);
            font.style = FontStyle::Normal;
        } else if st.italic {
            font.style = FontStyle::Italic;
        }
        Look {
            font,
            size: match (code, st.mark) {
                (true, _) if self.note.is_some() => (em * INLINE_CODE).round(),
                (true, _) => em * INLINE_CODE,
                (_, true) => em * MARK_SIZE,
                _ => em,
            },
            color,
            strike: st.strike,
            link: st.link.clone(),
            math,
        }
    }
}

/// `text`'s pen positions (one per byte and the end), its font's ascent and descent.
fn measure(text: &str, look: &Look, window: &Window) -> (Vec<f32>, (f32, f32)) {
    let runs = [paint::run(look, text.len())];
    let ts = window.text_system();
    let line = ts.shape_line(text.to_owned().into(), px(look.size), &runs, None);
    let mut xs = vec![f32::NAN; text.len() + 1];
    let glyphs = line.runs.iter().flat_map(|r| &r.glyphs);
    for g in glyphs.filter(|g| g.index < text.len()) {
        if xs[g.index].is_nan() {
            xs[g.index] = g.position.x.into();
        }
    }
    xs[text.len()] = line.width.into();
    let mut pen = 0.0;
    for x in &mut xs {
        if x.is_nan() {
            *x = pen;
        }
        pen = *x;
    }
    (xs, (line.ascent.into(), line.descent.into()))
}

/// The spans as pieces to wrap, their text, how each sits on a row.
fn pieces(el: &ParaEl, looks: &[Look], window: &Window) -> (Vec<Piece>, (String, Vec<Seat>)) {
    let (mut text, mut pieces, mut seats) = (String::new(), Vec::new(), Vec::new());
    for (tag, (span, look)) in el.spans.iter().zip(looks).enumerate() {
        // same bytes: the unit's text and a copy keep their places
        let words = span.text.replace(['\t', '\r'], " ");
        let code = look.math.is_none() && (span.style.code || span.style.math);
        let (mut xs, (mut up, mut down)) = measure(&words.replace('\n', " "), look, window);
        let mut pad = if code { CODE_CHIP().0 } else { 0.0 };
        if let Some(m) = &look.math {
            // one picture standing for its source's bytes
            xs = vec![0.0; words.len() + 1];
            xs[words.len()] = m.w;
            (up, down, pad) = (m.h - m.depth, m.depth, 1.0);
        }
        let tight = el.note.is_some();
        if code && tight {
            (up, down, pad) = NOTE_CHIP(look.size);
        }
        let math = look.math.is_some();
        seats.push(Seat {
            up,
            down,
            code,
            math,
            tight,
        });
        let at = text.len();
        text.push_str(&words);
        pieces.push(Piece {
            range: at..text.len(),
            xs,
            pad: (pad, pad),
            tag,
            glue: false,
        });
    }
    pieces.retain(|p| !p.range.is_empty());
    (pieces, (text, seats))
}

impl IntoElement for ParaEl {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

/// Each link's box on its rows with its span.
type Links = Vec<(usize, Hitbox)>;

impl Element for ParaEl {
    type RequestLayoutState = Rc<Vec<Look>>;
    type PrepaintState = (Hitbox, Links);

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let looks: Vec<Look> = (self.spans.iter())
            .map(|s| self.look(s, window, cx))
            .collect();
        let around = window.text_style();
        let lh = f32::from(around.line_height_in_pixels(window.rem_size()));
        let em = around.font_size.to_pixels(window.rem_size());
        let x = [around.to_run(1)];
        let main = window.text_system().shape_line("x".into(), em, &x, None);
        let font = (main.ascent.into(), main.descent.into());
        let (pieces, words) = pieces(self, &looks, window);
        let (laid, wraps) = (self.laid.clone(), around.white_space == WhiteSpace::Normal);
        let id = window.request_measured_layout(Default::default(), move |known, room, _, _| {
            let width = known.width.or(match room.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            let width = width.filter(|_| wraps).map_or(1.0e5, f32::from);
            let mut at = laid.0.borrow_mut();
            if at.width != Some(width) {
                at.rows = Rows::new(pieces.clone(), words.clone(), (lh, font), width);
                (at.width, at.lh) = (Some(width), lh);
            }
            size(px(at.rows.width().ceil()), px(at.rows.height()))
        });
        (id, Rc::new(looks))
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        looks: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) -> Self::PrepaintState {
        self.laid.0.borrow_mut().bounds = bounds;
        let whole = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let at = self.laid.0.borrow();
        let mut links = Links::new();
        for row in &at.rows.rows {
            for f in row.frags.iter().filter(|f| looks[f.tag].link.is_some()) {
                let corner = bounds.origin + point(px(f.x), px(row.top));
                let area = Bounds::new(corner, size(px(f.ink(&at.rows.text)), px(row.h)));
                links.push((f.tag, window.insert_hitbox(area, HitboxBehavior::Normal)));
            }
        }
        (whole, links)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        looks: &mut Self::RequestLayoutState,
        (whole, links): &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.set_cursor_style(CursorStyle::IBeam, whole);
        for (_, area) in links.iter() {
            window.set_cursor_style(CursorStyle::PointingHand, area);
        }
        let under = paint::hovered(links, window);
        self.draw(bounds, looks, under, window, cx);
        if let Some(id) = id.filter(|_| !links.is_empty()) {
            self.listen(id, std::mem::take(links), looks.clone(), window);
        }
    }
}

#[path = "para_paint.rs"]
mod paint;
