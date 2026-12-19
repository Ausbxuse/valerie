//! Line-based three-way merge, tuned for notes: when both sides add lines at the same spot (two
//! jots captured on different devices) both are kept; Home.times entries from both, once.

use similar::{capture_diff_slices, Algorithm, DiffOp};

/// One change: base lines `start..end` (empty: an insertion at `start`) and what's there now.
type Hunk<'a> = (usize, usize, &'a [&'a str]);

struct Side<'a> {
    /// `del[i]`: this side removed or rewrote base line `i`.
    del: Vec<bool>,
    /// `ins[g]`: lines this side added before base line `g` (`g == n` is the end).
    ins: Vec<Vec<&'a str>>,
    hunks: Vec<Hunk<'a>>,
}

/// Whether two changes touch the same base lines (or one adds lines inside what the other
/// rewrote) in different ways.
fn clash(a: &Hunk, b: &Hunk) -> bool {
    if a == b {
        return false;
    }
    let inside = |(s, e, _): &Hunk, g: usize| *s < g && g < *e;
    match (a.0 == a.1, b.0 == b.1) {
        (true, true) => false,
        (true, false) => inside(b, a.0),
        (false, true) => inside(a, b.0),
        (false, false) => a.0.max(b.0) < a.1.min(b.1),
    }
}

fn side<'a>(base: &[&str], other: &'a [&'a str]) -> Side<'a> {
    let mut s = Side {
        del: vec![false; base.len()],
        ins: vec![vec![]; base.len() + 1],
        hunks: vec![],
    };
    for op in capture_diff_slices(Algorithm::Myers, base, other) {
        let (old, old_len, new) = match op {
            DiffOp::Equal { .. } => continue,
            DiffOp::Delete {
                old_index, old_len, ..
            } => (old_index, old_len, &other[0..0]),
            DiffOp::Insert {
                old_index,
                new_index,
                new_len,
            } => (old_index, 0, &other[new_index..new_index + new_len]),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => (old_index, old_len, &other[new_index..new_index + new_len]),
        };
        s.del[old..old + old_len].fill(true);
        s.ins[old].extend_from_slice(new);
        s.hunks.push((old, old + old_len, new));
    }
    s
}

/// Merges `ours` and `theirs`, both edited from `base`; `None` when both sides rewrote the same
/// lines differently.
pub fn merge3(base: &str, ours: &str, theirs: &str) -> Option<String> {
    if ours == theirs || theirs == base {
        return Some(ours.to_string());
    }
    if ours == base {
        return Some(theirs.to_string());
    }
    let b: Vec<&str> = base.split('\n').collect();
    let o_lines: Vec<&str> = ours.split('\n').collect();
    let t_lines: Vec<&str> = theirs.split('\n').collect();
    let (o, t) = (side(&b, &o_lines), side(&b, &t_lines));
    if o.hunks.iter().any(|h| t.hunks.iter().any(|k| clash(h, k))) {
        return None;
    }
    let mut out: Vec<&str> = Vec::new();
    for g in 0..=b.len() {
        let (io, it) = (&o.ins[g], &t.ins[g]);
        if io == it || io.is_empty() {
            out.extend(it);
        } else if it.is_empty() {
            out.extend(io);
        } else {
            if g < b.len() && o.del[g] && t.del[g] {
                return None;
            }
            // Both added lines here: theirs, then any of ours not already there.
            out.extend(it);
            out.extend(io.iter().filter(|l| l.trim().is_empty() || !it.contains(l)));
        }
        if g < b.len() && !o.del[g] && !t.del[g] {
            out.push(b[g]);
        }
    }
    Some(out.join("\n"))
}

/// `Home.times` from two devices: every entry of both, once, oldest first.
pub fn merge_times(a: &str, b: &str) -> String {
    let mut lines: Vec<&str> = a
        .lines()
        .chain(b.lines())
        .filter(|l| l.contains('\t'))
        .collect();
    lines.sort();
    lines.dedup();
    lines.iter().map(|l| format!("{l}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::{merge3, merge_times};

    const BASE: &str = "---\ndate: 2026-10-27\n---\n\n## Todo\n\n## Inbox\n\n";

    #[test]
    fn jots_from_both_sides_are_kept() {
        let phone = BASE.replace("## Inbox\n", "## Inbox\n- 09:00 from phone\n");
        let desk = BASE.replace("## Inbox\n", "## Inbox\n- 10:00 from desk\n");
        let m = merge3(BASE, &phone, &desk).unwrap();
        assert!(
            m.contains("- 09:00 from phone") && m.contains("- 10:00 from desk"),
            "{m}"
        );
        assert_eq!(m.matches("## Inbox").count(), 1);
    }

    #[test]
    fn merges_and_conflicts() {
        let base = "## Todo\n- [ ] a\n- [ ] b\n\n## Inbox\n";
        let phone = "## Todo\n- [x] a\n- [ ] b\n\n## Inbox\n";
        let desk = "## Todo\n- [ ] a\n- [ ] b\n- [ ] c\n\n## Inbox\n- 10:00 hi\n";
        let m = merge3(base, phone, desk).unwrap();
        assert_eq!(
            m,
            "## Todo\n- [x] a\n- [ ] b\n- [ ] c\n\n## Inbox\n- 10:00 hi\n"
        );
        assert_eq!(merge3(base, phone, &m).unwrap(), m);
        let cases = [
            ("a\nb\nc\nd", "a\nX\nY\nZ", "a\nb\nc\nD", None),
            ("a\nb\nc\nd", "a\nX\nd", "a\nb\nC\nd", None),
            ("a\nb\nc", "a\nB1\nc", "a\nB2\nc", None),
            ("a\nb\nc\nd", "A\nb\nc\nd", "a\nb\nc\nD", Some("A\nb\nc\nD")),
            ("a\nb\nc", "a\nB\nc\nx", "a\nB\nc", Some("a\nB\nc\nx")),
        ];
        for (base, ours, theirs, want) in cases {
            assert_eq!(
                merge3(base, ours, theirs).as_deref(),
                want,
                "{ours:?} / {theirs:?}"
            );
        }
        let both = BASE.replace("## Todo\n", "## Todo\n- [ ] x ↻ 2026-10-26\n");
        assert_eq!(merge3(BASE, &both, &both).unwrap(), both);
    }

    #[test]
    fn times_entries_from_both_once_in_order() {
        let a = "2026-12-01 09:00\tadded\tTea\n";
        let b = "2026-11-30 08:00\tadded\tMilk\n2026-12-01 09:00\tadded\tTea\n";
        assert_eq!(
            merge_times(a, b),
            "2026-11-30 08:00\tadded\tMilk\n2026-12-01 09:00\tadded\tTea\n"
        );
    }
}
