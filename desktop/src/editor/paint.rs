//! Drawing nvim's grid in Maple Mono NF: nvim's highlight colours over the theme (its default text and ground are the theme's text and page), grounds merged into runs, same-style text shaped onto the cell pitch, wide characters alone, then the cursor in the mode's shape and the input method's preedit.

use gpui::Context;
use gpui::{
    App, BorderStyle, Bounds, Hsla, Pixels, Point, SharedString, StrikethroughStyle, TextAlign,
    TextRun, UnderlineStyle, Window, canvas, fill, outline, point, prelude::*, px, size,
};

use super::view::EditorView;

use super::grid::Cell;
use super::redraw::{Hl, Screen, Shape};
use crate::term::paint::{face, grounds};
use crate::theme::{Theme, hex, size as sz};

/// A cell's width: the face's advance at the editor's size.
pub fn cell_width(window: &Window) -> f32 {
    let ts = window.text_system();
    let id = ts.resolve_font(&face(false, false));
    let advance = ts.advance(id, px(sz::EDIT_FONT()), 'm');
    advance.map_or(sz::EDIT_FONT() * 0.6, |s| f32::from(s.width))
}

#[derive(Clone, PartialEq)]
pub(super) struct Style {
    fg: Hsla,
    bold: bool,
    italic: bool,
    /// (wavy, colour) of an underline.
    under: Option<(bool, Hsla)>,
    strike: bool,
}

/// One cell to draw; `None` in a row is a wide character's right half.
pub(super) struct Glyph {
    text: String,
    pub(super) bg: Option<Hsla>,
    style: Style,
}

/// A row's glyphs.
pub(super) type Cells = [Option<Glyph>];

/// One frame of the grid, read out of the screen at render time and painted later.
pub struct Frame {
    rows: Vec<Vec<Option<Glyph>>>,
    cursor: (usize, usize),
    shape: Shape,
    focused: bool,
    preedit: String,
    cell_w: f32,
    /// The smear cursor's quad while it travels (px from the grid's origin).
    pub smear: Option<[(f32, f32); 4]>,
    /// A scrolled window's rows while they glide, drawn instead of its grid rows.
    pub slide: Option<super::paint_slide::Shown>,
    cursor_colour: Hsla,
    /// While the command line is open the cursor is the caret there.
    away: bool,
    page: Hsla,
    text: Hsla,
}

/// A row of cells as glyphs in nvim's colours over the theme; the block cursor's letter (at
/// column `at`) in the page's colour.
pub(super) fn glyphs(s: &Screen, t: &Theme, row: &[Cell], at: Option<usize>) -> Vec<Option<Glyph>> {
    let plain = Hl::default();
    let colour = |c: Option<u32>, default: Hsla| c.map_or(default, |v| hex(v, 1.0));
    let glyph = |(c, cell): (usize, &Cell)| {
        let h = s.hl.get(&cell.hl).unwrap_or(&plain);
        let ground = h.bg.filter(|bg| *bg != s.default.1);
        let (mut fg, mut bg) = (colour(h.fg, t.text), ground.map(|v| hex(v, 1.0)));
        if h.reverse {
            (fg, bg) = (bg.unwrap_or(t.page), Some(fg));
        }
        if at == Some(c) {
            fg = t.page;
        }
        let sp = colour(h.special, fg);
        let style = Style {
            fg,
            bold: h.bold,
            italic: h.italic,
            under: (h.underline || h.undercurl).then_some((h.undercurl, sp)),
            strike: h.strikethrough,
        };
        let text = cell.text.clone();
        (!text.is_empty()).then_some(Glyph { text, bg, style })
    };
    row.iter().enumerate().map(glyph).collect()
}

impl Frame {
    pub fn new(s: &Screen, theme: &Theme, focused: bool, cell_w: f32, preedit: &str) -> Frame {
        let away = s.ext.cmdline.is_some();
        let block = focused && !away && s.shape() == Shape::Block;
        let rows = (0..s.grid.height)
            .map(|r| {
                let at = (block && s.cursor.0 == r).then_some(s.cursor.1);
                glyphs(s, theme, s.grid.row(r), at)
            })
            .collect();
        Frame {
            rows,
            cursor: s.cursor,
            shape: s.shape(),
            focused,
            preedit: preedit.into(),
            cell_w,
            smear: None,
            cursor_colour: theme.accent,
            slide: None,
            away,
            page: theme.page,
            text: theme.text,
        }
    }

    pub fn paint(&self, origin: Point<Pixels>, w: &mut Window, cx: &mut App) {
        let (cw, lh) = (self.cell_w, sz::EDIT_LINE());
        let at = |r: usize, c: usize| origin + point(px(c as f32 * cw), px(r as f32 * lh));
        let still = |r: &usize| self.slide.as_ref().is_none_or(|s| !s.covers(*r));
        for (r, row) in self.rows.iter().enumerate().filter(|(r, _)| still(r)) {
            grounds(at(r, 0), row, |g| g.bg, (cw, sz::EDIT_LINE()), w);
        }
        if let Some(s) = &self.slide {
            s.paint(origin, cw, w, cx);
        }
        let (r, c) = self.cursor;
        if !self.away {
            self.paint_cursor(origin, at(r, c), w);
        }
        for (r, row) in self.rows.iter().enumerate().filter(|(r, _)| still(r)) {
            texts(at(r, 0), row, cw, w, cx);
        }
        if !self.preedit.is_empty() && r < self.rows.len() {
            let n = self.preedit.chars().count().max(1) as f32;
            w.paint_quad(fill(
                Bounds::new(at(r, c), size(px(n * cw), px(lh))),
                self.page,
            ));
            let st = Style {
                fg: self.text,
                bold: false,
                italic: false,
                under: Some((false, self.text)),
                strike: false,
            };
            line(at(r, c), self.preedit.clone(), &st, None, w, cx);
        }
    }

    /// The cursor at its cell, or on its way there.
    fn paint_cursor(&self, origin: Point<Pixels>, at: Point<Pixels>, w: &mut Window) {
        let (r, c) = self.cursor;
        if let Some(q) = self.smear.filter(|_| self.focused) {
            let p = |i: usize| origin + point(px(q[i].0), px(q[i].1));
            let mut path = gpui::Path::new(p(0));
            for i in [1, 2, 3, 0] {
                path.line_to(p(i));
            }
            w.paint_path(path, self.cursor_colour);
        } else if r < self.rows.len() {
            let wide = self.rows[r].get(c + 1).is_some_and(Option::is_none);
            self.paint_shape(at, wide, w);
        }
    }

    /// The mode's shape when focused (a block's letter is drawn over it in the page colour);
    /// an outline when not.
    fn paint_shape(&self, at: Point<Pixels>, wide: bool, w: &mut Window) {
        let (cw, lh) = (self.cell_w, sz::EDIT_LINE());
        let width = if wide { 2.0 * cw } else { cw };
        let colour = self.cursor_colour;
        let quad = match (self.focused, self.shape) {
            (false, _) => outline(
                Bounds::new(at, size(px(width), px(lh))),
                colour,
                BorderStyle::Solid,
            ),
            (true, Shape::Block) => fill(Bounds::new(at, size(px(width), px(lh))), colour),
            (true, Shape::Vertical(_)) => {
                let s = w.scale_factor();
                let x = (f32::from(at.x) * s).round() / s;
                fill(
                    Bounds::new(point(px(x), at.y), size(px(sz::EDIT_BEAM), px(lh))),
                    colour,
                )
            }
            (true, Shape::Horizontal(p)) => {
                let h = (lh * f32::from(p) / 100.0).max(1.0);
                fill(
                    Bounds::new(point(at.x, at.y + px(lh - h)), size(px(width), px(h))),
                    colour,
                )
            }
        };
        w.paint_quad(quad);
    }
}

/// Same-style narrow cells shaped as one run forced onto the cell pitch; a wide one alone.
pub(super) fn texts(o: Point<Pixels>, row: &Cells, cw: f32, w: &mut Window, cx: &mut App) {
    let wide_at = |c: usize| row.get(c + 1).is_some_and(Option::is_none);
    let mut c = 0;
    while c < row.len() {
        let Some(first) = row[c].as_ref() else {
            c += 1;
            continue;
        };
        let (start, wide) = (c, wide_at(c));
        let mut s = String::new();
        while let Some(Some(g)) = row.get(c) {
            if c > start && (wide || wide_at(c) || g.style != first.style) {
                break;
            }
            s.push_str(&g.text);
            c += 1;
        }
        let st = &first.style;
        if !s.trim().is_empty() || st.under.is_some() || st.strike {
            let at = o + point(px(start as f32 * cw), px(0.0));
            line(at, s, st, (!wide).then_some(px(cw)), w, cx);
        }
    }
}

fn line(
    at: Point<Pixels>,
    text: String,
    st: &Style,
    force: Option<Pixels>,
    w: &mut Window,
    cx: &mut App,
) {
    let run = TextRun {
        len: text.len(),
        font: face(st.bold, st.italic),
        color: st.fg,
        background_color: None,
        underline: st.under.map(|(wavy, color)| UnderlineStyle {
            thickness: px(1.0),
            color: Some(color),
            wavy,
        }),
        strikethrough: st.strike.then_some(StrikethroughStyle {
            thickness: px(1.0),
            color: Some(st.fg),
        }),
    };
    let text = SharedString::from(text);
    let shaped = w
        .text_system()
        .shape_line(text, px(sz::EDIT_FONT()), &[run], force);
    let _ = shaped.paint(at, px(sz::EDIT_LINE()), TextAlign::Left, None, w, cx);
}

impl EditorView {
    /// Nothing drawn: nvim fitted to the page a rendered note covers.
    pub(super) fn fitted(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (view, origin) = (cx.entity(), self.origin.clone());
        let at = point(px(self.left_pad()), px(sz::EDIT_PAD_Y()));
        canvas(
            move |bounds, _, cx| {
                origin.set(bounds.origin + at);
                cx.defer(move |cx| view.update(cx, |v, _| v.fit(bounds)));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    /// nvim's composed grid, painted at the page's padding; nvim is fitted to it.
    pub(super) fn grid(
        &self,
        window: &Window,
        theme: &Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let focused = self.focus.is_focused(window) && window.is_window_active();
        let mut frame = Frame::new(&self.screen, theme, focused, self.cell_w, &self.preedit);
        frame.smear = self.motion.quad();
        let scale = window.scale_factor();
        frame.slide = super::paint_slide::Shown::of(&self.screen, theme, &self.motion, scale);
        let (view, origin, left) = (cx.entity(), self.origin.clone(), self.left_pad());
        canvas(
            move |bounds, _, cx| {
                let view = view.clone();
                cx.defer(move |cx| view.update(cx, |v, _| v.fit(bounds)));
            },
            move |bounds, _, window, cx| {
                let at = bounds.origin + point(px(left), px(sz::EDIT_PAD_Y()));
                origin.set(at);
                frame.paint(at, window, cx);
            },
        )
        .size_full()
    }
}
