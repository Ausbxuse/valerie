//! blink.cmp's completion state as cmp.lua sends it (`valerie_cmp`; no gpui): the menu's items, the selection and the keyword's cell, the documentation beside it and the signature help, and the menu's first shown row.

use std::ops::Range;

use rmpv::Value;

use super::decor::{items, num, text};
use super::redraw::entries;

/// Rows the menu shows at most (the user's 'pumheight', blink's max_height).
pub const MENU_ROWS: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub kind: String,
    pub detail: String,
    pub deprecated: bool,
    /// Byte indices of the label that matched the typed keyword.
    pub matched: Vec<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    pub items: Vec<Item>,
    pub selected: Option<usize>,
    /// Completing the command line (the menu hangs under the header's command line).
    pub cmdline: bool,
    /// The keyword's first cell (row, column) on nvim's screen.
    pub cell: (usize, usize),
}

/// A highlighted run of one line: its bytes, colour (`0xRRGGBB`), bold, italic.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub range: Range<usize>,
    pub fg: Option<u32>,
    pub bold: bool,
    pub italic: bool,
}

/// blink's documentation or signature window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doc {
    pub lines: Vec<String>,
    pub spans: Vec<Span>,
    /// The line drawn as the rule between the signature and the prose.
    pub sep: Option<usize>,
    /// Lines inside a code fence.
    pub code: Vec<usize>,
    /// The first line blink's window shows (scrolled with its keys).
    pub top: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cmp {
    pub menu: Option<Menu>,
    pub docs: Option<Doc>,
    /// The signature and the cursor's cell.
    pub sig: Option<(Doc, (usize, usize))>,
    /// The menu's first shown row.
    pub top: usize,
}

fn index(v: &Value) -> Option<usize> {
    v.as_i64().map(|i| i.max(0) as usize)
}

fn cell(map: &Value) -> (usize, usize) {
    let mut at = (0, 0);
    for (k, v) in entries(map) {
        match k {
            "row" => at.0 = index(v).unwrap_or(0),
            "col" => at.1 = index(v).unwrap_or(0),
            _ => {}
        }
    }
    at
}

fn item(a: &[Value]) -> Item {
    Item {
        label: text(a, 0),
        kind: text(a, 1),
        detail: text(a, 2),
        deprecated: a.get(3).and_then(Value::as_bool).unwrap_or(false),
        matched: a
            .get(4)
            .map_or(&[][..], items)
            .iter()
            .filter_map(index)
            .collect(),
    }
}

fn span(a: &[Value]) -> Option<Span> {
    let (s, e) = (num(a, 1)?.max(0) as usize, num(a, 2)?.max(0) as usize);
    let flag = |i: usize| a.get(i).and_then(Value::as_bool).unwrap_or(false);
    (e > s).then(|| Span {
        line: num(a, 0).unwrap_or(0).max(0) as usize,
        range: s..e,
        fg: num(a, 3).filter(|c| *c >= 0).map(|c| c as u32),
        bold: flag(4),
        italic: flag(5),
    })
}

fn menu(map: &Value) -> Option<Menu> {
    let mut m = Menu {
        cell: cell(map),
        ..Menu::default()
    };
    for (k, v) in entries(map) {
        match k {
            "items" => m.items = items(v).iter().map(|i| item(items(i))).collect(),
            "selected" => m.selected = v.as_i64().filter(|s| *s >= 1).map(|s| s as usize - 1),
            "cmdline" => m.cmdline = v.as_bool().unwrap_or(false),
            _ => {}
        }
    }
    m.selected = m.selected.filter(|s| *s < m.items.len());
    (!m.items.is_empty()).then_some(m)
}

fn doc(map: &Value) -> Option<Doc> {
    let mut d = Doc::default();
    for (k, v) in entries(map) {
        let list = items(v);
        match k {
            "lines" => {
                d.lines = list
                    .iter()
                    .map(|l| l.as_str().unwrap_or("").into())
                    .collect()
            }
            "spans" => d.spans = list.iter().filter_map(|s| span(items(s))).collect(),
            "sep" => d.sep = v.as_i64().filter(|s| *s >= 0).map(|s| s as usize),
            "code" => d.code = list.iter().filter_map(index).collect(),
            "top" => d.top = index(v).unwrap_or(0),
            _ => {}
        }
    }
    (!d.lines.iter().all(|l| l.trim().is_empty())).then_some(d)
}

impl Cmp {
    /// Takes a `valerie_cmp` notification; true when anything shown changed.
    pub fn notify(&mut self, method: &str, args: &[Value]) -> bool {
        if method != "valerie_cmp" {
            return false;
        }
        let mut new = Cmp::default();
        for (k, v) in args.first().map(entries).into_iter().flatten() {
            match k {
                "menu" => new.menu = menu(v),
                "docs" => new.docs = doc(v),
                "sig" => new.sig = doc(v).map(|d| (d, cell(v))),
                _ => {}
            }
        }
        new.top = match (&self.menu, &new.menu) {
            (Some(a), Some(b)) if a.items.len() == b.items.len() && a.cell == b.cell => self.top,
            _ => 0,
        };
        if let Some(m) = &new.menu {
            new.top = first_row(new.top, m.selected, m.items.len());
        }
        let changed = new != *self;
        *self = new;
        changed
    }
}

/// The first row shown so that the selection stays in view.
pub fn first_row(top: usize, selected: Option<usize>, len: usize) -> usize {
    let top = match selected {
        Some(s) if s < top => s,
        Some(s) if s >= top + MENU_ROWS => s + 1 - MENU_ROWS,
        _ => top,
    };
    top.min(len.saturating_sub(MENU_ROWS))
}

#[cfg(test)]
#[path = "cmp_tests.rs"]
mod tests;
