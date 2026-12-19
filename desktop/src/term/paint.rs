//! Drawing the screen in Maple Mono NF: grounds merged into runs, text in same-style runs forced onto the cell grid (box drawing as shapes over its cells), wide characters alone, then the cursor and the input method's preedit.

use std::sync::Arc;

use super::bell::Emu;
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::CursorShape;
use gpui::{
    App, BorderStyle, Bounds, ContentMask, Font, FontFeatures, FontStyle, FontWeight, Hsla, Pixels,
    Point, RenderImage, SharedString, StrikethroughStyle, TextAlign, TextRun, UnderlineStyle,
    Window, fill, font, outline, point, px, size,
};

use super::boxdraw::{self, is_box};
use super::glyph::{Glyph, glyph, join_clusters};
use super::palette::Palette;
use super::pictures::Run;
use crate::fonts::MONO;
use crate::theme::size as sz;

/// One frame of the screen, read out of the emulator at render time and painted later.
pub struct Frame {
    pub(super) rows: Vec<Vec<Option<Glyph>>>,
    /// (row, column, shape), when the cursor is in view.
    pub(super) cursor: Option<(usize, usize, CursorShape)>,
    pub cell_w: f32,
    /// The column has the keyboard: a filled cursor; otherwise an outline.
    focused: bool,
    preedit: String,
    cursor_colour: Hsla,
    page: Hsla,
    text: Hsla,
    /// The first row's y (px, ≤ 0): a part row while the scrollback sits between lines.
    pub(super) shift: f32,
    /// Inline pictures on these rows, and sprites to drop (`pictures.rs`).
    pub(super) pictures: (Vec<Run>, Vec<Arc<RenderImage>>),
}

/// The mono face without ligatures: a terminal shows each character as typed.
pub fn face(bold: bool, italic: bool) -> Font {
    let off = |f: &str| (f.into(), 0);
    Font {
        features: FontFeatures(Arc::new(vec![off("calt"), off("liga")])),
        weight: if bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        style: if italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
        ..font(MONO)
    }
}

/// A cell's width: the face's advance, unrounded, as the glyphs are forced onto it.
pub fn cell_width(window: &Window) -> f32 {
    let ts = window.text_system();
    let id = ts.resolve_font(&face(false, false));
    let advance = ts.advance(id, px(sz::TERM_FONT), 'm');
    advance.map_or(sz::TERM_FONT * 0.6, |s| f32::from(s.width))
}

impl Frame {
    pub fn new(term: &Emu, pal: &Palette, focused: bool, cell_w: f32) -> Frame {
        let content = term.renderable_content();
        let offset = i32::try_from(content.display_offset).unwrap_or(0);
        let cur = content.cursor;
        let crow = usize::try_from(cur.point.line.0 + offset).ok();
        let cursor = crow
            .filter(|_| cur.shape != CursorShape::Hidden)
            .map(|r| (r, cur.point.column.0, cur.shape));
        let block = focused && cur.shape == CursorShape::Block;
        let mut rows: Vec<Vec<Option<Glyph>>> = Vec::new();
        for ix in content.display_iter {
            let row = usize::try_from(ix.point.line.0 + offset).unwrap_or(0);
            if rows.len() <= row {
                rows.resize_with(row + 1, Vec::new);
            }
            let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
            if ix.cell.flags.intersects(spacer) {
                rows[row].push(None);
                continue;
            }
            let selected = content.selection.is_some_and(|s| s.contains(ix.point));
            let mut g = glyph(ix.cell, pal, selected);
            if block && cursor.is_some_and(|(r, c, _)| (r, c) == (row, ix.point.column.0)) {
                g.fg = pal.bg;
            }
            rows[row].push(Some(g));
        }
        rows.iter_mut().for_each(|r| join_clusters(r));
        Frame {
            rows,
            cursor,
            cell_w,
            focused,
            preedit: String::new(),
            cursor_colour: pal.cursor,
            page: pal.bg,
            text: pal.fg,
            shift: 0.0,
            pictures: Default::default(),
        }
    }

    pub fn with_preedit(mut self, text: &str) -> Frame {
        self.preedit = text.to_string();
        self
    }

    pub fn paint(&self, origin: Point<Pixels>, w: &mut Window, cx: &mut App) {
        let (cw, lh) = (self.cell_w, sz::TERM_LINE);
        let cols = self.rows.last().map_or(0, Vec::len);
        let shown = self.rows.len() - usize::from(self.shift < 0.0);
        let extent = size(px(cols as f32 * cw), px(shown as f32 * lh));
        let shift = self.shift;
        let at = |r: usize, c: usize| origin + point(px(c as f32 * cw), px(r as f32 * lh + shift));
        let mask = ContentMask {
            bounds: Bounds::new(origin, extent),
        };
        w.with_content_mask(Some(mask), |w| {
            w.paint_layer(Bounds::new(origin, extent), |w| {
                for (r, row) in self.rows.iter().enumerate() {
                    grounds(at(r, 0), row, |g| g.bg, (cw, sz::TERM_LINE), w);
                }
                let (runs, gone) = (&self.pictures.0, self.pictures.1.clone());
                super::pictures::paint(runs, gone, at(0, 0), (cw, sz::TERM_LINE), w);
                let cursor = self.cursor.filter(|(r, _, _)| *r < self.rows.len());
                if let Some((r, c, shape)) = cursor {
                    let wide = self.rows[r].get(c + 1).is_some_and(Option::is_none);
                    self.paint_cursor(at(r, c), shape, wide, w);
                }
                for (r, row) in self.rows.iter().enumerate() {
                    texts(at(r, 0), row, cw, w, cx);
                }
                if let Some((r, c, _)) = cursor.filter(|_| !self.preedit.is_empty()) {
                    self.paint_preedit(at(r, c), w, cx);
                }
            })
        });
    }

    /// A filled block (its letter drawn over it in the page colour), a beam on whole device
    /// pixels, an underline; unfocused or hollow, an outline.
    fn paint_cursor(&self, at: Point<Pixels>, shape: CursorShape, wide: bool, w: &mut Window) {
        let (cw, lh) = (self.cell_w, sz::TERM_LINE);
        let width = if wide { 2.0 * cw } else { cw };
        let colour = self.cursor_colour;
        let quad = match (self.focused, shape) {
            (true, CursorShape::Block) => fill(Bounds::new(at, size(px(width), px(lh))), colour),
            (true, CursorShape::Beam) => {
                let s = w.scale_factor();
                let x = ((f32::from(at.x) - sz::TERM_BEAM * 0.5) * s).round() / s;
                let bar = size(px(sz::TERM_BEAM), px(lh));
                fill(Bounds::new(point(px(x), at.y), bar), colour)
            }
            (true, CursorShape::Underline) => {
                let base = point(at.x, at.y + px(lh - 2.0));
                fill(Bounds::new(base, size(px(width), px(2.0))), colour)
            }
            _ => {
                let b = Bounds::new(at, size(px(width), px(lh)));
                outline(b, colour, BorderStyle::Solid)
            }
        };
        w.paint_quad(quad);
    }

    /// The input method's text being composed, underlined over the cells at the cursor.
    fn paint_preedit(&self, at: Point<Pixels>, w: &mut Window, cx: &mut App) {
        let cols = self.preedit.chars().count().max(1) as f32 * self.cell_w;
        let ground = Bounds::new(at, size(px(cols), px(sz::TERM_LINE)));
        w.paint_quad(fill(ground, self.page));
        let st = Style(self.text, false, false, true, false);
        line(at, self.preedit.clone(), &st, None, w, cx);
    }
}

/// Each run of one ground in a grid row as one quad, `lh` tall; a wide character's spacer
/// (a `None` after it) takes its ground. Shared with the editor's grid.
pub fn grounds<G>(
    origin: Point<Pixels>,
    row: &[Option<G>],
    bg: impl Fn(&G) -> Option<Hsla>,
    (cw, lh): (f32, f32),
    w: &mut Window,
) {
    let bg_at = |c: usize| match &row[c] {
        Some(g) => bg(g),
        None => c.checked_sub(1).and_then(|p| row[p].as_ref()).and_then(&bg),
    };
    let mut c = 0;
    while c < row.len() {
        let Some(ground) = bg_at(c) else {
            c += 1;
            continue;
        };
        let start = c;
        while c < row.len() && bg_at(c) == Some(ground) {
            c += 1;
        }
        let at = origin + point(px(start as f32 * cw), px(0.0));
        let extent = size(px((c - start) as f32 * cw), px(lh));
        w.paint_quad(fill(Bounds::new(at, extent), ground));
    }
}

#[derive(PartialEq)]
struct Style(Hsla, bool, bool, bool, bool);

fn style(g: &Glyph) -> Style {
    let f = g.flags;
    Style(
        g.fg,
        f.contains(Flags::BOLD),
        f.contains(Flags::ITALIC),
        f.intersects(Flags::ALL_UNDERLINES),
        f.contains(Flags::STRIKEOUT),
    )
}

/// Same-style narrow cells shaped as one run on the cell pitch; a wide one on its own.
fn texts(origin: Point<Pixels>, row: &[Option<Glyph>], cw: f32, w: &mut Window, cx: &mut App) {
    let mut c = 0;
    while c < row.len() {
        let Some(first) = row[c].as_ref() else {
            c += 1;
            continue;
        };
        let st = style(first);
        let wide = first.flags.contains(Flags::WIDE_CHAR);
        let start = c;
        let mut s = String::new();
        while let Some(Some(g)) = row.get(c) {
            let joins = c == start || (!wide && !g.flags.contains(Flags::WIDE_CHAR));
            if !joins || style(g) != st {
                break;
            }
            let hidden = g.flags.contains(Flags::HIDDEN) || g.text == "\0";
            let mut chars = g.text.chars();
            let boxed = chars
                .next()
                .filter(|b| !hidden && is_box(*b) && chars.next().is_none());
            if let Some(b) = boxed {
                let x = f32::from(origin.x) + c as f32 * cw;
                boxdraw::paint(b, x, f32::from(origin.y), cw, sz::TERM_LINE, g.fg, w);
            }
            s.push_str(if hidden || boxed.is_some() {
                " "
            } else {
                &g.text
            });
            c += 1;
            if wide {
                break;
            }
        }
        if !s.trim().is_empty() || st.3 || st.4 {
            let at = origin + point(px(start as f32 * cw), px(0.0));
            let force = (!wide).then_some(px(cw));
            line(at, s, &st, force, w, cx);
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
    let Style(color, bold, italic, under, strike) = *st;
    let run = TextRun {
        len: text.len(),
        font: face(bold, italic),
        color,
        background_color: None,
        underline: under.then_some(UnderlineStyle {
            thickness: px(1.0),
            color: Some(color),
            wavy: false,
        }),
        strikethrough: strike.then_some(StrikethroughStyle {
            thickness: px(1.0),
            color: Some(color),
        }),
    };
    let shaped =
        w.text_system()
            .shape_line(SharedString::from(text), px(sz::TERM_FONT), &[run], force);
    let _ = shaped.paint(at, px(sz::TERM_LINE), TextAlign::Left, None, w, cx);
}
