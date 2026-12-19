//! Where a note's blocks and items sit, from its source lines (iter-864's layout): the space above
//! a block only for the blank lines before it, an item's marker and text on its line's own columns.

use std::rc::Rc;

use crate::agents::prose::Block;
use crate::theme::size::{REPLY_FONT, REPLY_LINE, cp};

/// Each block's first and last line (1-based), and the columns its text stands after (in ems).
#[derive(Clone, Debug, Default)]
pub struct Src {
    pub at: Rc<Vec<(usize, usize)>>,
    pub lead: Rc<Vec<Prefix>>,
}

/// Where an item's marker starts, its middle, and where its text starts (px from the block's left).
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Prefix {
    pub start: f32,
    pub mark: f32,
    pub text: f32,
}

impl Src {
    pub fn new(lines: &[String], at: Vec<(usize, usize)>) -> Src {
        let lead = |a: &(usize, usize)| prefix(lines.get(a.0 - 1).map_or("", |l| l.as_str()), 1.0);
        Src {
            lead: Rc::new(at.iter().map(lead).collect()),
            at: Rc::new(at),
        }
    }

    /// The space above block `i`: iter-864's for the one blank line before it, half a row for
    /// each of several, and a heading's own.
    pub fn above(&self, blocks: &[Rc<Block>], i: usize) -> f32 {
        let Some(p) = i.checked_sub(1) else {
            return 0.0;
        };
        let (prev, cur) = (&*blocks[p], &*blocks[i]);
        let line = |b: usize, end: bool| self.at.get(b).map_or(0, |a| if end { a.1 } else { a.0 });
        let blank = match line(i, false).saturating_sub(line(p, true) + 1) {
            0 => 0.0,
            1 => cp(blank(prev, cur)),
            n => n as f32 * (REPLY_LINE() * 0.5).round(),
        };
        blank
            + cp(match cur {
                Block::Heading(1, _) => 38.0,
                Block::Heading(2, _) => 32.0,
                Block::Heading(..) => 24.0,
                _ => 0.0,
            })
    }

    /// The columns before an item's text, as its line has them: an indent's space a third of
    /// an em, a marker's character its own width.
    pub fn prefix(&self, i: usize) -> Prefix {
        let (em, at) = (REPLY_FONT(), self.lead.get(i).copied().unwrap_or_default());
        Prefix {
            start: at.start * em,
            mark: at.mark * em,
            text: at.text * em,
        }
    }
}

fn prefix(line: &str, em: f32) -> Prefix {
    let quoted = line.trim_start_matches(['>', ' ']);
    let line = match line.trim_start().starts_with('>') {
        true => quoted,
        false => line,
    };
    let body = line.trim_start();
    let width = |s: &str| s.chars().map(|c| advance(c) * em).sum::<f32>();
    let start = width(&line[..line.len() - body.len()]);
    let marker = body.find(' ').map_or(0, |n| n + 1);
    let bullet = matches!(body.get(..marker), Some("- " | "* " | "+ "));
    let number = body[..marker].trim_end().trim_end_matches(['.', ')']);
    let number = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
    if !bullet && !number {
        return Prefix {
            start,
            mark: start,
            text: start,
        };
    }
    let after = start + width(&body[..marker]);
    let task = body[marker..]
        .get(..4)
        .filter(|t| t.starts_with('[') && t.ends_with("] "));
    let (mark, text) = match task {
        Some(t) => (after + width(&t[..3]) / 2.0, after + width(t)),
        None => (start + width(&body[..1]) / 2.0, after),
    };
    Prefix { start, mark, text }
}

/// A prefix character's width in ems of Geist, a space's at the least.
fn advance(c: char) -> f32 {
    match c {
        '-' => 0.41,
        '[' | ']' => 0.36,
        'x' | 'X' | '*' => 0.52,
        '+' | '0'..='9' => 0.6,
        '\t' => 4.0 / 3.0,
        _ => 1.0 / 3.0,
    }
}

/// The space of one blank line between two blocks (at scale 1; iter-864's `gap_h`).
fn blank(prev: &Block, cur: &Block) -> f32 {
    let plain = |b: &Block| {
        matches!(
            b,
            Block::Para(_) | Block::Heading(..) | Block::Item { panel: None, .. } | Block::Meta(_)
        )
    };
    match (prev, cur) {
        (_, Block::Heading(..)) => 4.0,
        (Block::Heading(1, _), _) => 10.0,
        (Block::Heading(2, _), _) => 8.0,
        (Block::Heading(..), _) => 4.0,
        _ if !plain(prev) || !plain(cur) => 12.0,
        (Block::Para(_), Block::Para(_)) => 16.0,
        (Block::Item { .. }, _) => 8.0,
        _ => 4.0,
    }
}

#[cfg(test)]
mod tests {
    use super::{Src, prefix};
    use crate::agents::prose::placed;

    #[test]
    fn only_blank_lines_part_blocks() {
        let md = "one\n- a\n- b\n\n# T\n\ntwo\n\n\n\nthree";
        let lines: Vec<String> = md.lines().map(str::to_owned).collect();
        let (blocks, at) = placed(md);
        let blocks: Vec<_> = blocks.into_iter().map(std::rc::Rc::new).collect();
        let src = Src::new(&lines, at);
        let gaps: Vec<f32> = (0..blocks.len()).map(|i| src.above(&blocks, i)).collect();
        let cp = crate::theme::size::cp;
        let half = (crate::theme::size::REPLY_LINE() * 0.5).round();
        assert_eq!(
            gaps,
            [0.0, 0.0, 0.0, cp(4.0) + cp(38.0), cp(10.0), 3.0 * half]
        );
    }

    #[test]
    fn a_marker_takes_its_own_columns() {
        let near = |a: f32, b: f32| (a - b).abs() < 0.1;
        let bullet = prefix("- tea", 12.8);
        assert!(near(bullet.text, 9.5), "{bullet:?}");
        let nested = prefix("  - tea", 12.8);
        assert!(near(nested.text - bullet.text, 2.0 * 12.8 / 3.0));
        let task = prefix("- [ ] tea", 12.8);
        assert!(near(task.text, 27.3), "{task:?}");
        assert_eq!(prefix("> - tea", 12.8), bullet);
        assert_eq!(prefix("more", 12.8).text, 0.0);
    }
}
