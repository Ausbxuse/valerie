//! Tests of the gutter's plan: hybrid numbers, folds, git bars and wedges, indent guides.

use super::*;
use crate::editor::decor::Hunk;

fn rows(indents: &[Option<usize>]) -> Vec<VisRow> {
    let row = |(r, i): (usize, &Option<usize>)| VisRow {
        y: r as f32 * 10.0,
        r: r as i64,
        indent: *i,
        end: 8,
    };
    indents.iter().enumerate().map(row).collect()
}

fn view(curline: i64) -> View {
    View {
        topline: 1,
        curline,
        lines: 5,
    }
}

#[test]
fn numbers_are_hybrid_and_stop_at_the_buffers_end() {
    let d = Decor::default();
    let p = plan(&d, view(3), &rows(&[Some(0); 7]), 10.0, false);
    let nums: Vec<(&str, bool)> = p.nums.iter().map(|n| (n.1.as_str(), n.2)).collect();
    let want = [
        ("2", false),
        ("1", false),
        ("3", true),
        ("1", false),
        ("2", false),
    ];
    assert_eq!(nums, want);
    assert_eq!(p.band, None);
    assert_eq!(
        plan(&d, view(3), &rows(&[Some(0); 3]), 10.0, true).band,
        Some(20.0)
    );
}

#[test]
fn a_closed_fold_skips_its_lines() {
    assert_eq!(row_line(1, 2, &[(2, 9)]), 10);
    assert_eq!(row_line(4, 0, &[]), 4);
}

#[test]
fn git_bars_cover_their_rows_and_a_deletion_wedges_below_its_line() {
    let d = Decor {
        hunks: vec![
            Hunk {
                start: 2,
                count: 2,
                kind: HunkKind::Add,
            },
            Hunk {
                start: 4,
                count: 0,
                kind: HunkKind::Delete,
            },
        ],
        ..Decor::default()
    };
    let p = plan(&d, view(1), &rows(&[Some(0); 5]), 10.0, false);
    assert_eq!(p.git, [(11.0, 29.0, HunkKind::Add)]);
    assert_eq!(p.wedges, [40.0]);
}

#[test]
fn guides_run_over_deeper_rows_and_light_the_cursors_block() {
    let d = Decor {
        sw: 4,
        ..Decor::default()
    };
    let r = rows(&[Some(0), Some(4), None, Some(8), Some(0)]);
    let p = plan(&d, view(4), &r, 10.0, false);
    assert_eq!(p.guides, [(0, 10.0, 40.0, false), (4, 30.0, 40.0, true)]);
}

#[test]
fn measure_finds_the_lead_and_the_end() {
    assert_eq!(measure(["", " ", "a", "b", " "].into_iter()), (Some(2), 4));
    assert_eq!(measure([" ", ""].into_iter()), (None, 0));
}

#[test]
fn a_diagnostics_box_covers_its_range_on_its_row() {
    let d = Decor {
        diags: vec![crate::editor::decor::Diag {
            lnum: 2,
            col: 3,
            end_lnum: 2,
            end_col: 7,
            ..Default::default()
        }],
        ..Decor::default()
    };
    let b = diag_boxes(&d, view(1), &rows(&[Some(0); 3]), 8.0, 10.0);
    assert_eq!(b, [([24.0, 10.0, 32.0, 10.0], (2, 3))]);
}
