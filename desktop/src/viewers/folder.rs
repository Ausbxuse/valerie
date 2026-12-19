//! A picture's neighbours for `n` and `p`: the pictures of its folder in natural name order
//! (`img2` before `img10`), wrapping at the ends.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use super::kind::{self, Kind};

/// The picture `step` away from `path` in its folder; `None` when it is alone.
pub fn neighbour(path: &Path, step: i32) -> Option<PathBuf> {
    let dir = path.parent()?;
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| matches!(kind::of(Path::new(n)), Some(Kind::Image | Kind::Svg)))
        .collect();
    names.sort_by(|a, b| natural_cmp(a, b));
    let current = path.file_name()?.to_str()?;
    let next = step_in(&names, current, step)?;
    (next != current).then(|| dir.join(next))
}

/// The name `step` away from `current`, wrapping; an unknown `current` counts from the first.
fn step_in<'a>(names: &'a [String], current: &str, step: i32) -> Option<&'a str> {
    if names.is_empty() {
        return None;
    }
    let i = names.iter().position(|n| n == current).unwrap_or(0) as i64;
    let at = (i + i64::from(step)).rem_euclid(names.len() as i64) as usize;
    names.get(at).map(String::as_str)
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Chunk {
    Number(u64),
    Text(String),
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    chunks(a).cmp(&chunks(b))
}

fn chunks(s: &str) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(first) = rest.chars().next() {
        let digits = first.is_ascii_digit();
        let end = rest
            .find(|c: char| c.is_ascii_digit() != digits)
            .unwrap_or(rest.len());
        let (run, tail) = rest.split_at(end);
        out.push(if digits {
            Chunk::Number(run.parse().unwrap_or(u64::MAX))
        } else {
            Chunk::Text(run.to_lowercase())
        });
        rest = tail;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{natural_cmp, step_in};

    #[test]
    fn neighbours_in_natural_order() {
        let mut names: Vec<String> = ["img10.png", "IMG2.png", "a.png", "img1.png"]
            .map(String::from)
            .to_vec();
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(names, ["a.png", "img1.png", "IMG2.png", "img10.png"]);
        let check = [
            ("a.png", 1, Some("img1.png")),
            ("a.png", -1, Some("img10.png")),
            ("img10.png", 1, Some("a.png")),
            ("img1.png", 6, Some("img10.png")),
            ("gone.png", 1, Some("img1.png")),
        ];
        for (current, step, want) in check {
            assert_eq!(step_in(&names, current, step), want, "{current} {step}");
        }
        assert_eq!(step_in(&[], "a.png", 1), None);
    }
}
