//! A screen's inline pictures, as iter-864's: each kept while some cell (on screen or in the
//! scrollback) carries its tag, read back per frame as runs of cells, and painted fitted into
//! its cell box (aspect kept, top left), cut to the cells that still carry it; a picture no cell
//! holds leaves the GPU's atlas.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use alacritty_terminal::grid::{Dimensions, Grid, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Cell;
use gpui::{Bounds, ContentMask, Corners, Pixels, Point, RenderImage, Window, point, px, size};

use super::images::{Decoded, untag};

/// One picture: its sprite, pixel size and cell box.
pub struct Pic {
    image: Arc<RenderImage>,
    px: (u32, u32),
    cols: u16,
    rows: u16,
}

#[derive(Default)]
pub struct Pictures {
    next: u64,
    shown: HashMap<u64, Arc<Pic>>,
    /// Sprites of pictures gone, to drop from the atlas at the next paint.
    gone: Vec<Arc<RenderImage>>,
}

/// Where part of a picture shows: rows `rows` and columns `cols` of the frame still carry it.
#[derive(Clone)]
pub struct Run {
    pic: Arc<Pic>,
    /// The frame row and column of the picture's top left (row < 0: scrolled off the top).
    top: i32,
    left: u16,
    rows: std::ops::Range<i32>,
    cols: std::ops::Range<u16>,
}

impl Pictures {
    /// Keeps `pic`; its number for the cells' tags.
    pub fn add(&mut self, pic: Decoded) -> u64 {
        let px = pic.rgba.dimensions();
        let image = crate::viewers::picture::bgra(pic.rgba);
        let (cols, rows) = (pic.cols, pic.rows);
        self.next += 1;
        let p = Pic {
            image,
            px,
            cols,
            rows,
        };
        self.shown.insert(self.next, Arc::new(p));
        self.next
    }

    /// Every picture goes (its screen went); numbers are never reused.
    pub fn clear(&mut self) {
        self.gone
            .extend(self.shown.drain().map(|(_, p)| p.image.clone()));
    }

    /// Forgets pictures no cell carries any more (written over, erased, out of the history).
    pub fn prune(&mut self, grid: &Grid<Cell>) {
        let mut live = HashSet::new();
        for l in -(grid.history_size() as i32)..grid.screen_lines() as i32 {
            let row = &grid[Line(l)];
            let tags = (0..grid.columns()).filter_map(|c| tag(&row[Column(c)]));
            live.extend(tags.map(|(n, _, _)| n));
        }
        let gone = self.shown.extract_if(|n, _| !live.contains(n));
        self.gone.extend(gone.map(|(_, p)| p.image.clone()));
    }

    /// The runs on the frame whose rows are `rows` (frame row 0 first): each row's stretches of
    /// one picture's cells, merged with the run above when it spans the same columns.
    pub fn runs<'a>(&self, rows: impl Iterator<Item = &'a Row<Cell>>) -> Vec<Run> {
        let mut runs: Vec<Run> = Vec::new();
        if self.shown.is_empty() {
            return runs;
        }
        for (r, row) in rows.enumerate() {
            for run in self.stretches(row, r as i32) {
                let above = runs.iter_mut().find(|x| {
                    Arc::ptr_eq(&x.pic, &run.pic)
                        && (x.top, x.left, x.cols.clone(), x.rows.end)
                            == (run.top, run.left, run.cols.clone(), run.rows.start)
                });
                match above {
                    Some(x) => x.rows.end = run.rows.end,
                    None => runs.push(run),
                }
            }
        }
        runs
    }

    /// Frame row `r`'s stretches of consecutive cells of one picture.
    fn stretches(&self, row: &Row<Cell>, r: i32) -> Vec<Run> {
        let mut out: Vec<Run> = Vec::new();
        for c in 0..row.len() {
            let Some((n, dx, dy)) = tag(&row[Column(c)]) else {
                continue;
            };
            let Some(pic) = self.shown.get(&n) else {
                continue;
            };
            let (top, left, c) = (r - i32::from(dy), (c as u16).saturating_sub(dx), c as u16);
            match out.last_mut() {
                Some(x)
                    if Arc::ptr_eq(&x.pic, pic)
                        && (x.top, x.left, x.cols.end) == (top, left, c) =>
                {
                    x.cols.end += 1;
                }
                _ => out.push(Run {
                    pic: pic.clone(),
                    top,
                    left,
                    rows: r..r + 1,
                    cols: c..c + 1,
                }),
            }
        }
        out
    }

    /// The sprites to drop from the atlas (taken).
    pub fn take_gone(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.gone)
    }
}

impl super::screen::Screen {
    /// The pictures of a frame of `rows` rows ending at the screen's last (a glide's part row
    /// above it included), and the sprites to drop.
    pub fn frame_pictures(&mut self, rows: usize) -> (Vec<Run>, Vec<Arc<RenderImage>>) {
        let grid = self.term.grid();
        let extra = rows as i32 - grid.screen_lines() as i32;
        let first = -(grid.display_offset() as i32) - extra;
        let lines = (0..rows as i32).map(|r| &grid[Line(first + r)]);
        (self.pictures.runs(lines), self.pictures.take_gone())
    }
}

fn tag(cell: &Cell) -> Option<(u64, u16, u16)> {
    untag(cell.hyperlink()?.uri())
}

/// A picture fitted into its cell box at `origin`, aspect kept.
fn fit(origin: Point<Pixels>, p: &Pic, cw: f32, lh: f32) -> Bounds<Pixels> {
    let (bw, bh) = (f32::from(p.cols) * cw, f32::from(p.rows) * lh);
    let s = (bw / p.px.0 as f32).min(bh / p.px.1 as f32);
    Bounds::new(origin, size(px(p.px.0 as f32 * s), px(p.px.1 as f32 * s)))
}

/// Paints `runs` on a grid drawn from `origin`, each cut to its cells; drops `gone` first.
pub fn paint(
    runs: &[Run],
    gone: Vec<Arc<RenderImage>>,
    origin: Point<Pixels>,
    (cw, lh): (f32, f32),
    w: &mut Window,
) {
    for g in gone {
        let _ = w.drop_image(g);
    }
    for run in runs {
        let at = |c: u16, r: i32| origin + point(px(f32::from(c) * cw), px(r as f32 * lh));
        let clip = Bounds::from_corners(
            at(run.cols.start, run.rows.start),
            at(run.cols.end, run.rows.end),
        );
        let fitted = fit(at(run.left, run.top), &run.pic, cw, lh);
        let image = run.pic.image.clone();
        w.with_content_mask(Some(ContentMask { bounds: clip }), |w| {
            let _ = w.paint_image(fitted, Corners::default(), image, 0, false);
        });
    }
}
