//! The code view's gutter drawn by the app (iter-864's zed-editor, decor/paint.rs): in a native window (a code buffer alone in its tab, decor.lua) the grid starts 44 px in, the line numbers (hybrid relative) right-aligned at 28, git bars at 33 and deletion wedges; under the text the indent guides and the insert-mode line band, after it an error's first line. Also where the grid sits and how many cells fit.

use gpui::{
    App, Bounds, Corners, Edges, Path, Pixels, Point, SharedString, TextAlign, TextRun, Window,
    canvas, point, prelude::*, px, quad, size,
};

use super::decor::HunkKind;
use super::decor_plan::{Plan, View, VisRow, measure, plan};
use super::view::EditorView;
use crate::term::paint::face;
use crate::theme::decor::{self as dc, Pal};
use crate::theme::{Theme, size as sz};

/// The plan and what it is painted with, for one frame.
struct Gutter {
    plan: Plan,
    pal: Pal,
    left: f32,
    cell_w: f32,
    rows_h: f32,
}

impl EditorView {
    /// The app draws the gutter: nvim's window is native and no other window shares the screen.
    pub(super) fn native(&self) -> bool {
        self.notes.decor.native && self.screen.wins.split().is_none() && self.down.is_none()
    }

    /// The grid's left edge in the page: past the gutter in a native window, else the padding.
    pub(super) fn left_pad(&self) -> f32 {
        if self.native() {
            dc::GUTTER_W()
        } else {
            sz::EDIT_PAD_X()
        }
    }

    /// The grid's right edge from the page's: the scrollbar's track in a native window.
    pub(super) fn right_pad(&self) -> f32 {
        match self.native() {
            true => sz::EDIT_BAR_W(),
            false => sz::EDIT_PAD_X(),
        }
    }

    /// The grid that fits the column, in cells; nvim is told when it changes.
    pub(super) fn fit(&mut self, bounds: Bounds<Pixels>) {
        let cells = |room: Pixels, pad: f32, cell: f32| {
            let n = ((f32::from(room) - pad) / cell).floor().max(1.0);
            n.min(f32::from(u16::MAX)) as u16
        };
        let pad_x = self.left_pad() + self.right_pad();
        self.page_h = f32::from(bounds.size.height);
        let cols = cells(bounds.size.width, pad_x, self.cell_w);
        let rows = cells(bounds.size.height, 2.0 * sz::EDIT_PAD_Y(), sz::EDIT_LINE());
        if let Some(s) = self.session.as_mut() {
            s.resize((cols, rows));
        }
    }

    /// The native window's rows this frame (from its own grid) and where it is in its buffer.
    pub(super) fn vis_rows(&self) -> Option<(Vec<VisRow>, View)> {
        let d = &self.notes.decor;
        let (g, v) = self.screen.views.0.iter().find(|(_, v)| v.win == d.win)?;
        let place = self.screen.wins.places.get(g)?;
        let grid = self.screen.wins.grids.get(g)?;
        let row = |r: usize| {
            let (indent, end) = measure(grid.row(r).iter().map(|c| c.text.as_str()));
            let y = (place.row.max(0) as usize + r) as f32 * sz::EDIT_LINE();
            VisRow {
                y,
                r: r as i64,
                indent,
                end,
            }
        };
        let view = View {
            topline: v.top as i64 + 1,
            curline: v.cursor as i64 + 1,
            lines: v.lines.max(1) as i64,
        };
        Some(((0..place.height).map(row).collect(), view))
    }

    fn gutter(&self, theme: &Theme) -> Option<Gutter> {
        let (rows, view) = self.vis_rows()?;
        let insert = self.screen.mode.starts_with("insert");
        let lh = sz::EDIT_LINE();
        Some(Gutter {
            plan: plan(&self.notes.decor, view, &rows, lh, insert),
            pal: Pal::of(theme),
            left: self.left_pad(),
            cell_w: self.cell_w,
            rows_h: rows.len() as f32 * lh,
        })
    }

    /// The layers under the grid (band, guides) and over it (numbers, git, errors).
    pub(super) fn gutter_layers(&self, theme: &Theme) -> Option<[gpui::AnyElement; 2]> {
        if !self.native() {
            return None;
        }
        let under = std::rc::Rc::new(self.gutter(theme)?);
        let over = under.clone();
        let full =
            |c: gpui::Canvas<()>| c.absolute().top_0().left_0().size_full().into_any_element();
        Some([
            full(canvas(|_, _, _| {}, move |b, _, w, _| under.under(b, w))),
            full(canvas(|_, _, _| {}, move |b, _, w, cx| over.over(b, w, cx))),
        ])
    }
}

fn snap(v: f32, w: &Window) -> f32 {
    (v * w.scale_factor()).round() / w.scale_factor()
}

impl Gutter {
    fn origin(&self, b: Bounds<Pixels>) -> (f32, f32) {
        (
            f32::from(b.origin.x) + self.left,
            f32::from(b.origin.y) + sz::EDIT_PAD_Y(),
        )
    }

    fn under(&self, b: Bounds<Pixels>, w: &mut Window) {
        let (ox, oy) = self.origin(b);
        let lh = sz::EDIT_LINE();
        if let Some(y) = self.plan.band {
            let width = f32::from(b.size.width) - sz::EDIT_BAR_W();
            let at = Bounds::new(point(b.origin.x, px(oy + y)), size(px(width), px(lh)));
            w.paint_quad(gpui::fill(at, self.pal.band));
        }
        for &(col, y0, y1, on) in &self.plan.guides {
            let x = snap(ox + col as f32 * self.cell_w, w);
            let at = Bounds::new(point(px(x), px(oy + y0)), size(px(1.0), px(y1 - y0)));
            let c = if on {
                self.pal.guide_on
            } else {
                self.pal.guide
            };
            w.paint_quad(gpui::fill(at, c));
        }
    }

    fn over(&self, b: Bounds<Pixels>, w: &mut Window, cx: &mut App) {
        let (ox, oy) = self.origin(b);
        let gut = ox - dc::GUTTER_W();
        let clip = Bounds::new(
            point(b.origin.x, px(oy)),
            size(b.size.width, px(self.rows_h)),
        );
        w.with_content_mask(Some(gpui::ContentMask { bounds: clip }), |w| {
            for (y, n, cur) in &self.plan.nums {
                let c = if *cur { self.pal.num_cur } else { self.pal.num };
                let line = shape(n, c, w);
                let x = snap(gut + dc::NUM_RIGHT() - f32::from(line.width), w);
                let _ = line.paint(
                    at(x, oy + y),
                    px(sz::EDIT_LINE()),
                    TextAlign::Left,
                    None,
                    w,
                    cx,
                );
            }
            let gx = snap(gut + dc::GIT_X(), w);
            for &(y0, y1, k) in &self.plan.git {
                let at = Bounds::new(
                    at(gx, oy + y0),
                    size(px(dc::GIT_W()), px((y1 - y0).max(2.0))),
                );
                w.paint_quad(rounded(at, 1.0, self.kind(k)));
            }
            let ws = dc::GIT_W() + 1.5;
            for &y in &self.plan.wedges {
                wedge(w, gx - 1.0, oy + y - ws, (ws * 1.6, ws * 2.0), self.pal.del);
            }
            for (y, col, msg) in &self.plan.inline {
                let c = self.pal.err.opacity(0.78);
                let x = ox + *col as f32 * self.cell_w;
                let m = dc::SEV_MARK();
                let mark = Bounds::new(
                    at(x + 1.0, oy + y + (sz::EDIT_LINE() - m) / 2.0 + 1.0),
                    size(px(m * 0.8), px(m * 0.8)),
                );
                w.paint_quad(rounded(mark, m * 0.4, c.opacity(0.62)));
                let line = shape(msg, c, w);
                let tx = snap(x + m + dc::SEV_GAP(), w);
                let _ = line.paint(
                    at(tx, oy + y),
                    px(sz::EDIT_LINE()),
                    TextAlign::Left,
                    None,
                    w,
                    cx,
                );
            }
        });
    }

    fn kind(&self, k: HunkKind) -> gpui::Hsla {
        match k {
            HunkKind::Add => self.pal.add,
            HunkKind::Change => self.pal.change,
            HunkKind::Delete => self.pal.del,
        }
    }
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn rounded(b: Bounds<Pixels>, r: f32, c: gpui::Hsla) -> gpui::PaintQuad {
    let none = gpui::transparent_black();
    quad(
        b,
        Corners::all(px(r)),
        c,
        Edges::default(),
        none,
        gpui::BorderStyle::Solid,
    )
}

fn shape(text: &str, colour: gpui::Hsla, w: &mut Window) -> gpui::ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: face(false, false),
        color: colour,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let text = SharedString::from(text.to_owned());
    w.text_system()
        .shape_line(text, px(sz::EDIT_FONT()), &[run], None)
}

/// A deletion's wedge: a small triangle pointing into the code.
fn wedge(w: &mut Window, x: f32, y: f32, (wd, h): (f32, f32), c: gpui::Hsla) {
    let mut path = Path::new(at(x, y));
    path.line_to(at(x + wd, y + h / 2.0));
    path.line_to(at(x, y + h));
    path.line_to(at(x, y));
    w.paint_path(path, c);
}
