//! nvim's `redraw` notifications applied to the screen (no gpui): grid lines and scrolls, highlights, default colours, the cursor and its shape per mode, the ext chrome (ext.rs); `apply` says when a batch ends in `flush`, the moment the screen is whole and worth drawing.

use std::collections::HashMap;

use rmpv::Value;

use super::ext::Ext;
use super::grid::Grid;
use super::windows::Windows;

/// How a highlight id draws (`hl_attr_define`); colours are `0xRRGGBB`, `None` the default.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hl {
    pub fg: Option<u32>,
    pub bg: Option<u32>,
    pub special: Option<u32>,
    pub reverse: bool,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub undercurl: bool,
    pub strikethrough: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Block,
    /// A bar along the bottom, this percent of the cell high.
    Horizontal(u8),
    /// A bar at the left, this percent of the cell wide.
    Vertical(u8),
}

/// The screen as of the last event.
#[derive(Clone, Debug, Default)]
pub struct Screen {
    /// The composed screen: grid 1 with the windows' grids over it (windows.rs).
    pub grid: Grid,
    pub wins: Windows,
    /// Each window's view of its buffer (the scrollbar's).
    pub views: super::bar::Views,
    pub hl: HashMap<u64, Hl>,
    /// `default_colors_set`: (foreground, background).
    pub default: (u32, u32),
    /// (row, column).
    pub cursor: (usize, usize),
    /// The cursor shape of each mode, by `mode_change`'s index.
    pub shapes: Vec<Shape>,
    pub mode: String,
    pub mode_index: usize,
    /// The command line, last message and completion menu nvim leaves to us.
    pub ext: Ext,
    /// How far each window scrolled since the last flush (the smooth scroll's).
    pub deltas: super::scroll_glide::Deltas,
}

impl Screen {
    /// Applies one `redraw` notification's batches; true when one of them was a `flush`.
    pub fn apply(&mut self, params: &[Value]) -> bool {
        let mut flushed = false;
        for batch in params.iter().filter_map(Value::as_array) {
            let Some(name) = batch.first().and_then(Value::as_str) else {
                continue;
            };
            for args in &batch[1..] {
                let args = args.as_array().map_or(&[][..], Vec::as_slice);
                flushed |= self.event(name, args);
            }
        }
        self.grid = self.wins.compose();
        let (g, r, c) = self.wins.cursor;
        if let Some(at) = self.wins.to_screen(g, r, c) {
            self.cursor = at;
        }
        flushed
    }

    /// The header's four-letter word for nvim's mode.
    pub fn mode_word(&self) -> &'static str {
        match self.mode.as_str() {
            "insert" | "showmatch" => "INSR",
            "replace" => "RPLC",
            "visual" => "VISL",
            "visual_select" | "select" => "SLCT",
            "operator" => "OPER",
            "terminal" => "TERM",
            "more" | "more_lastline" => "MORE",
            m if m.starts_with("cmdline") => "CMND",
            _ => "NORM",
        }
    }

    pub fn shape(&self) -> Shape {
        self.shapes
            .get(self.mode_index)
            .copied()
            .unwrap_or_default()
    }

    fn event(&mut self, name: &str, a: &[Value]) -> bool {
        if name == "win_viewport" {
            self.deltas.viewport(a);
        }
        if self.views.event(name, a) {
            return false;
        }
        if self.wins.event(name, a) {
            return false;
        }
        match name {
            "flush" => return true,
            "hl_attr_define" => {
                let hl = a.get(1).map(hl_from).unwrap_or_default();
                self.hl.insert(u(a, 0) as u64, hl);
            }
            "default_colors_set" => self.default = (u(a, 0) as u32, u(a, 1) as u32),
            "mode_info_set" => {
                let list = a.get(1).and_then(Value::as_array).map_or(&[][..], |v| v);
                self.shapes = list.iter().map(shape_from).collect();
            }
            "mode_change" => {
                self.mode = a.first().and_then(Value::as_str).unwrap_or_default().into();
                self.mode_index = u(a, 1);
            }
            _ => {
                self.ext.event(name, a);
                if name == "popupmenu_show" {
                    self.menu_on_screen(u(a, 4) as u64);
                }
            }
        }
        false
    }
}

impl Screen {
    /// The completion menu's anchor, given on its window's grid, as a screen cell.
    fn menu_on_screen(&mut self, grid: u64) {
        let Some(m) = self.ext.menu.as_mut().filter(|m| !m.on_cmdline) else {
            return;
        };
        if let Some(at) = self.wins.to_screen(grid, m.at.0, m.at.1) {
            m.at = at;
        }
    }
}

pub(super) fn u(a: &[Value], k: usize) -> usize {
    a.get(k).and_then(Value::as_u64).unwrap_or(0) as usize
}

/// `grid_line`'s cells: `[text]`, `[text, hl]` or `[text, hl, repeat]`.
pub(super) fn runs(cells: &[Value]) -> Vec<(String, Option<u64>, usize)> {
    let run = |c: &Vec<Value>| {
        let text = c.first().and_then(Value::as_str).unwrap_or(" ").to_owned();
        let hl = c.get(1).and_then(Value::as_u64);
        let repeat = c.get(2).and_then(Value::as_u64).unwrap_or(1) as usize;
        (text, hl, repeat)
    };
    cells.iter().filter_map(Value::as_array).map(run).collect()
}

pub(super) fn entries(map: &Value) -> impl Iterator<Item = (&str, &Value)> {
    let pairs = map.as_map().map_or(&[][..], Vec::as_slice);
    pairs.iter().filter_map(|(k, v)| Some((k.as_str()?, v)))
}

fn hl_from(map: &Value) -> Hl {
    let mut h = Hl::default();
    for (k, v) in entries(map) {
        let colour = v.as_u64().map(|c| c as u32);
        let on = v.as_bool().unwrap_or(false);
        match k {
            "foreground" => h.fg = colour,
            "background" => h.bg = colour,
            "special" => h.special = colour,
            "reverse" => h.reverse = on,
            "bold" => h.bold = on,
            "italic" => h.italic = on,
            "underline" => h.underline = on,
            "undercurl" => h.undercurl = on,
            "strikethrough" => h.strikethrough = on,
            _ => {}
        }
    }
    h
}

fn shape_from(map: &Value) -> Shape {
    let mut kind = "block";
    let mut percent = 25u8;
    for (k, v) in entries(map) {
        match k {
            "cursor_shape" => kind = v.as_str().unwrap_or("block"),
            "cell_percentage" => percent = v.as_u64().unwrap_or(25).clamp(1, 100) as u8,
            _ => {}
        }
    }
    match kind {
        "horizontal" => Shape::Horizontal(percent),
        "vertical" => Shape::Vertical(percent),
        _ => Shape::Block,
    }
}

#[cfg(test)]
#[path = "redraw_tests.rs"]
mod tests;
