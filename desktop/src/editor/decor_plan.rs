//! The gutter's plan (no gpui; iter-864's decor/plan.rs): from the decorations, the window's view and its rows on screen, where the line numbers (hybrid relative), git bars and deletion wedges, indent guides (the cursor's block brighter), the insert-mode line band and the errors at the line end go.

use super::decor::{Decor, HunkKind};

/// Where the window is (its `win_viewport`, 1-based lines).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub topline: i64,
    pub curline: i64,
    pub lines: i64,
}

/// One screen row of the window: its y (px from the grid's top), its row (0 = the window's
/// first), the blank cells it starts with (None: a blank row) and where its text ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisRow {
    pub y: f32,
    pub r: i64,
    pub indent: Option<usize>,
    pub end: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// The current line's band (insert mode), its y.
    pub band: Option<f32>,
    /// (y, text, the cursor's line)
    pub nums: Vec<(f32, String, bool)>,
    /// (top, bottom, kind) of a git bar.
    pub git: Vec<(f32, f32, HunkKind)>,
    /// A deletion's wedge, at a y between rows.
    pub wedges: Vec<f32>,
    /// (screen column, top, bottom, the cursor's block)
    pub guides: Vec<(usize, f32, f32, bool)>,
    /// (y, screen column, first line of the message): errors 3 cells after the text.
    pub inline: Vec<(f32, usize, String)>,
}

/// A row's blank lead and text end, from its cells' texts.
pub fn measure<'a>(texts: impl Iterator<Item = &'a str>) -> (Option<usize>, usize) {
    let (mut lead, mut end) = (None, 0);
    for (i, t) in texts.enumerate() {
        if !(t.is_empty() || t == " ") {
            lead.get_or_insert(i);
            end = i + 1;
        }
    }
    (lead, end)
}

/// The buffer line of row `r` (0-based from `topline`), past closed folds.
pub fn row_line(topline: i64, r: i64, folds: &[(i64, i64)]) -> i64 {
    let mut l = topline;
    for _ in 0..r {
        l = folds.iter().find(|f| f.0 == l).map_or(l, |f| f.1) + 1;
    }
    l
}

/// Indent levels of the rows (a blank row takes the smaller of its neighbours').
pub fn levels(rows: &[VisRow], lines: &[i64], last: i64, sw: usize, leftcol: usize) -> Vec<usize> {
    let sw = sw.max(1);
    let own: Vec<Option<usize>> = rows
        .iter()
        .zip(lines)
        .map(|(r, &l)| match l > last {
            true => Some(0),
            false => r.indent.map(|i| (i + leftcol) / sw),
        })
        .collect();
    (0..rows.len())
        .map(|i| {
            own[i].unwrap_or_else(|| {
                let up = own[..i].iter().rev().find_map(|x| *x).unwrap_or(0);
                let down = own[i + 1..].iter().find_map(|x| *x).unwrap_or(0);
                up.min(down)
            })
        })
        .collect()
}

pub fn plan(d: &Decor, v: View, rows: &[VisRow], lh: f32, insert: bool) -> Plan {
    let mut p = Plan::default();
    let lines: Vec<i64> = rows
        .iter()
        .map(|r| row_line(v.topline, r.r, &d.folds))
        .collect();
    let real = |l: i64| l >= 1 && l <= v.lines;
    for (row, &l) in rows.iter().zip(&lines).filter(|(_, l)| real(**l)) {
        let cur = l == v.curline;
        if cur && insert {
            p.band = Some(row.y);
        }
        let n = if cur { l } else { (l - v.curline).abs() };
        p.nums.push((row.y, n.to_string(), cur));
        let err = d.diags.iter().find(|g| g.lnum == l && g.sev == 1);
        if let Some(g) = err {
            let msg = g.msg.lines().next().unwrap_or_default().to_owned();
            p.inline.push((row.y, row.end + 3, msg));
        }
    }
    git(&mut p, d, rows, &lines, lh, real);
    guides(&mut p, d, v, rows, &lines, lh);
    p
}

/// Bars over the rows of an added or changed hunk, a wedge under a deletion.
fn git(
    p: &mut Plan,
    d: &Decor,
    rows: &[VisRow],
    lines: &[i64],
    lh: f32,
    real: impl Fn(i64) -> bool,
) {
    for h in &d.hunks {
        if h.kind == HunkKind::Delete {
            let (line, below) = if h.start == 0 {
                (1, 0.0)
            } else {
                (h.start, lh)
            };
            if let Some(i) = lines.iter().position(|&l| l == line) {
                p.wedges.push(rows[i].y + below);
            }
            continue;
        }
        let (a, b) = (h.start, h.start + h.count.max(1) - 1);
        let on = |i: &usize| lines[*i] >= a && lines[*i] <= b && real(lines[*i]);
        let hit: Vec<usize> = (0..rows.len()).filter(on).collect();
        if let (Some(&f), Some(&t)) = (hit.first(), hit.last()) {
            p.git.push((rows[f].y + 1.0, rows[t].y + lh - 1.0, h.kind));
        }
    }
}

/// A guide per indent level over each run of rows deeper than it; the cursor's block brighter.
fn guides(p: &mut Plan, d: &Decor, v: View, rows: &[VisRow], lines: &[i64], lh: f32) {
    let lv = levels(rows, lines, v.lines, d.sw, d.leftcol);
    let ci = lines.iter().position(|&l| l == v.curline);
    let active = ci.and_then(|i| lv[i].checked_sub(1).map(|lvl| (i, lvl)));
    for lvl in 0..lv.iter().copied().max().unwrap_or(0) {
        let Some(col) = (lvl * d.sw).checked_sub(d.leftcol) else {
            continue;
        };
        let mut i = 0;
        while i < rows.len() {
            if lv[i] > lvl {
                let start = i;
                while i + 1 < rows.len() && lv[i + 1] > lvl {
                    i += 1;
                }
                let on = active.is_some_and(|(c, a)| a == lvl && (start..=i).contains(&c));
                p.guides.push((col, rows[start].y, rows[i].y + lh, on));
            }
            i += 1;
        }
    }
}

/// The diagnostics' underlined ranges on the rows, for the pointer: (x, y, w, h) in px from the
/// grid's origin and the diagnostic's (line, col).
pub fn diag_boxes(
    d: &Decor,
    v: View,
    rows: &[VisRow],
    cw: f32,
    lh: f32,
) -> Vec<([f32; 4], (i64, usize))> {
    let mut out = Vec::new();
    for row in rows {
        let l = row_line(v.topline, row.r, &d.folds);
        for g in d
            .diags
            .iter()
            .filter(|g| g.lnum <= l && l <= g.end_lnum.max(g.lnum))
        {
            let a = if g.lnum == l { g.col } else { 0 };
            let b = if g.end_lnum <= l {
                g.end_col
            } else {
                row.end + d.leftcol
            };
            let a = a.saturating_sub(d.leftcol);
            let b = b.saturating_sub(d.leftcol).max(a + 1);
            out.push((
                [a as f32 * cw, row.y, (b - a) as f32 * cw, lh],
                (g.lnum, g.col),
            ));
        }
    }
    out
}

#[cfg(test)]
#[path = "decor_plan_tests.rs"]
mod tests;
