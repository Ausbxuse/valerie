//! The code view's decorations as nvim's shim (decor.lua) sends them (no gpui): whether the current window is native (a code buffer alone in its tab: the app draws its gutter), its git hunks, diagnostics, closed folds and breadcrumbs.

use rmpv::Value;

use super::redraw::entries;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HunkKind {
    Add,
    Change,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    /// First added line (1-based); for a deletion the line above it (0: the top).
    pub start: i64,
    pub count: i64,
    pub kind: HunkKind,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Diag {
    pub lnum: i64,
    pub col: usize,
    pub end_lnum: i64,
    pub end_col: usize,
    /// 1 error, 2 warning, 3 info, 4 hint.
    pub sev: u8,
    pub msg: String,
    pub source: String,
    pub code: String,
}

impl Diag {
    /// Whether the character at (line, byte column) is in its range (an empty one: its first).
    pub fn covers(&self, at: (i64, usize)) -> bool {
        let start = (self.lnum, self.col);
        start <= at && at < (self.end_lnum, self.end_col).max((self.lnum, self.col + 1))
    }
}

/// The current window's decorations (`valerie_editor`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Decor {
    pub native: bool,
    pub win: i64,
    /// `shiftwidth`, an indent guide's step.
    pub sw: usize,
    pub leftcol: usize,
    pub hunks: Vec<Hunk>,
    pub diags: Vec<Diag>,
    /// Closed folds in view (first, last line).
    pub folds: Vec<(i64, i64)>,
    /// (keyword, name) of each scope around the cursor, outermost first.
    pub crumbs: Vec<(String, String)>,
    /// The colour scheme's keyword, function and type colours (`0xRRGGBB`).
    pub colors: [Option<u32>; 3],
}

pub(super) fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(&[][..], Vec::as_slice)
}

pub(super) fn num(a: &[Value], i: usize) -> Option<i64> {
    a.get(i).and_then(Value::as_i64)
}

pub(super) fn text(a: &[Value], i: usize) -> String {
    a.get(i).and_then(Value::as_str).unwrap_or("").to_owned()
}

fn hunk(a: &[Value]) -> Option<Hunk> {
    let kind = match a.get(2).and_then(Value::as_str) {
        Some("add") => HunkKind::Add,
        Some("delete" | "topdelete") => HunkKind::Delete,
        _ => HunkKind::Change,
    };
    Some(Hunk {
        start: num(a, 0)?,
        count: num(a, 1).unwrap_or(0),
        kind,
    })
}

fn diag(a: &[Value]) -> Option<Diag> {
    let col = |i| num(a, i).unwrap_or(0).max(0) as usize;
    Some(Diag {
        lnum: num(a, 0)?,
        col: col(1),
        end_lnum: num(a, 2).unwrap_or(0),
        end_col: col(3),
        sev: num(a, 4).unwrap_or(1).clamp(1, 4) as u8,
        msg: text(a, 5),
        source: text(a, 6),
        code: text(a, 7),
    })
}

impl Decor {
    /// The notification's payload (`args[0]`, a map).
    pub fn parse(args: &[Value]) -> Option<Decor> {
        let map = args.first().filter(|v| v.as_map().is_some())?;
        let mut d = Decor {
            sw: 4,
            ..Decor::default()
        };
        for (k, v) in entries(map) {
            let list = items(v).iter().map(items);
            match k {
                "native" => d.native = v.as_bool().unwrap_or(false),
                "win" => d.win = v.as_i64().unwrap_or(0),
                "sw" => d.sw = v.as_i64().unwrap_or(4).clamp(1, 16) as usize,
                "leftcol" => d.leftcol = v.as_i64().unwrap_or(0).max(0) as usize,
                "hunks" => d.hunks = list.filter_map(hunk).collect(),
                "diags" => d.diags = list.filter_map(diag).collect(),
                "folds" => {
                    d.folds = list
                        .filter_map(|f| Some((num(f, 0)?, num(f, 1)?)))
                        .collect()
                }
                "crumbs" => d.crumbs = list.map(|c| (text(c, 0), text(c, 1))).collect(),
                "colors" => {
                    for (name, c) in entries(v) {
                        let i = ["kw", "fn", "ty"].iter().position(|n| *n == name);
                        let c = c.as_i64().filter(|c| *c >= 0).map(|c| c as u32);
                        if let Some(i) = i {
                            d.colors[i] = c;
                        }
                    }
                }
                _ => {}
            }
        }
        Some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arr(v: Vec<Value>) -> Value {
        Value::Array(v)
    }

    #[test]
    fn reads_the_shims_payload() {
        let map = Value::Map(vec![
            ("native".into(), true.into()),
            ("win".into(), 1000.into()),
            ("sw".into(), 2.into()),
            (
                "hunks".into(),
                arr(vec![arr(vec![12.into(), 2.into(), "add".into()])]),
            ),
            ("folds".into(), arr(vec![arr(vec![3.into(), 9.into()])])),
            (
                "crumbs".into(),
                arr(vec![arr(vec!["impl".into(), "Spring".into()])]),
            ),
            (
                "colors".into(),
                Value::Map(vec![
                    ("kw".into(), 0xff0000.into()),
                    ("fn".into(), (-1).into()),
                ]),
            ),
        ]);
        let d = Decor::parse(&[map]).unwrap();
        assert!(d.native);
        assert_eq!((d.win, d.sw), (1000, 2));
        let add = Hunk {
            start: 12,
            count: 2,
            kind: HunkKind::Add,
        };
        assert_eq!(d.hunks, [add]);
        assert_eq!(d.folds, [(3, 9)]);
        assert_eq!(d.crumbs, [("impl".to_string(), "Spring".to_string())]);
        assert_eq!(d.colors, [Some(0xff0000), None, None]);
        assert_eq!(Decor::parse(&[Value::Nil]), None);
    }
}
