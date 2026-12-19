//! A note read for drawing (iter-864's live view; no gpui): its blocks with the lines each comes from, Obsidian's front matter, titled callouts and wiki links read, the rows they are drawn in with a guess of each one's height, its words and outline; kept until its text changes.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use super::live_marks::{callout_title, front_matter};
use super::outline::Head;
use crate::agents::prose::{Block, Marker, Span, Style, placed, spans_mut};
use crate::agents::prose_el::note_el::{self, Src};
use crate::theme::size::{REPLY_FONT, REPLY_LINE};

/// A note's blocks, each one's first and last line (1-based), and the rows they are drawn in.
#[derive(Clone, Debug, Default)]
pub struct Read {
    pub blocks: Vec<Rc<Block>>,
    pub src: Src,
    pub rows: Rc<Vec<(usize, usize)>>,
    /// The bytes of each block's lines, for the guess of a row's height.
    sizes: Rc<Vec<usize>>,
    /// The note's words and its outline.
    pub words: u64,
    pub heads: Rc<Vec<Head>>,
}

/// The note last read, by its text's number (`Notes::text`) and its file.
#[derive(Default)]
pub struct Kept(RefCell<Option<Last>>);

type Last = ((u64, Option<String>), Rc<Read>);

impl Kept {
    /// The note's blocks, read again only when its text (`text`: a number never used twice) or
    /// file changed.
    pub fn read(&self, text: u64, lines: &[String], path: Option<&str>) -> Rc<Read> {
        let mut kept = self.0.borrow_mut();
        match &*kept {
            Some(((t, p), read)) if *t == text && p.as_deref() == path => read.clone(),
            _ => {
                let read = Rc::new(Read::of(lines, path));
                *kept = Some(((text, path.map(str::to_owned)), read.clone()));
                read
            }
        }
    }
}

impl Read {
    /// `[[wiki]]` links are read as links to their files in the note's folder.
    pub fn of(lines: &[String], path: Option<&str>) -> Read {
        let meta = front_matter(lines);
        let titles: Vec<_> = lines.iter().map(|l| callout_title(l)).collect();
        let plain = lines.iter().zip(&titles).enumerate().map(|(i, (l, t))| {
            match t {
                _ if i < meta => String::new(),
                // the kind alone on its line, as the parser wants it
                Some(end) => l[..*end].to_owned(),
                None => l.clone(),
            }
        });
        let md = plain.collect::<Vec<_>>().join("\n");
        let md = match path.and_then(|p| Path::new(p).parent()) {
            Some(dir) => super::wiki::linked(&md, dir),
            None => md,
        };
        let (mut blocks, mut at) = placed(&md);
        for (b, (first, _)) in blocks.iter_mut().zip(&at) {
            let Block::Callout {
                head: true, spans, ..
            } = b
            else {
                continue;
            };
            // the kind stands out, the title after it doesn't
            spans.iter_mut().for_each(|s| s.style.bold = true);
            if let Some(Some(end)) = titles.get(first - 1)
                && !lines[first - 1][*end..].trim().is_empty()
            {
                spans.push(plain_span(&format!(" {}", lines[first - 1][*end..].trim())));
            }
        }
        blocks.iter_mut().for_each(dress);
        if meta > 0 {
            blocks.insert(0, Block::Meta(lines[..meta].to_vec()));
            at.insert(0, (1, meta));
        }
        let blocks: Vec<_> = blocks.into_iter().map(Rc::new).collect();
        let size = |&(a, b): &(usize, usize)| lines[a - 1..b].iter().map(|l| l.len()).sum();
        Read {
            rows: Rc::new(note_el::rows(&blocks)),
            sizes: Rc::new(at.iter().map(size).collect()),
            src: Src::new(lines, at),
            words: super::notes::words(lines),
            heads: Rc::new(super::outline::outline(lines)),
            blocks,
        }
    }

    /// The block holding `line` (1-based); none on a blank line between blocks.
    pub fn block_of(&self, line: usize) -> Option<usize> {
        let at = &self.src.at;
        let past = at.partition_point(|a| a.0 <= line);
        at[..past].iter().rposition(|a| a.1 >= line)
    }

    /// The row block `block` is drawn in.
    pub fn row_of(&self, block: usize) -> usize {
        self.rows
            .partition_point(|r| r.1 <= block)
            .min(self.rows.len() - 1)
    }

    /// About how tall a row never laid out is, `width` wide (px).
    pub fn guess(&self, (from, to): (usize, usize), width: f32) -> f32 {
        let fits = (width / (0.5 * REPLY_FONT())).max(1.0);
        let tall = |i: usize| {
            let (a, b) = self.src.at[i];
            let lines = match &*self.blocks[i] {
                Block::Image(_) | Block::Figure { .. } => 12.0,
                Block::Code { .. } | Block::Table { .. } | Block::Meta(_) => (b - a + 1) as f32,
                _ => (self.sizes[i] as f32 / fits).ceil().max(1.0),
            };
            self.src.above(&self.blocks, i) + lines * REPLY_LINE()
        };
        (from..to).map(tall).sum()
    }
}

/// A note's own look, beyond a reply's: done tasks struck through, quotes italic.
fn dress(b: &mut Block) {
    let (done, quote) = (
        matches!(
            b,
            Block::Item {
                marker: Marker::Task(true),
                ..
            }
        ),
        matches!(b, Block::Quote(..)),
    );
    if done || quote {
        for s in spans_mut(b).into_iter().flatten() {
            s.style.strike |= done;
            s.style.italic |= quote;
        }
    }
}

fn plain_span(text: &str) -> Span {
    Span {
        text: text.to_owned(),
        style: Style::default(),
    }
}
