//! A reply's Markdown as flat blocks of styled spans (pulldown-cmark), and the gaps between them.
//!
//! API: `blocks(markdown) -> Vec<Block>`, `gap(prev, cur) -> f32` (on-screen px). Drawn by
//! `prose_el.rs`. Lists flatten to `Item`s with their depth; a quote's paragraphs are `Quote`s.

use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

pub use pulldown_cmark::Alignment as Align;
pub use pulldown_cmark::BlockQuoteKind as Callout;

#[path = "prose_aside.rs"]
mod aside;
#[path = "prose_drawn.rs"]
mod drawn;
#[path = "prose_fig.rs"]
pub mod fig;
pub use fig::FigKind;
#[path = "prose_gap.rs"]
mod gaps;
pub use gaps::gap;

#[path = "prose_links.rs"]
mod links;
#[path = "prose_list.rs"]
mod list;
pub use list::Marker;
#[path = "prose_media.rs"]
pub mod media;
pub use media::Picture;
#[path = "prose_place.rs"]
mod place;
pub use place::placed;
#[path = "prose_table.rs"]
mod table;

#[path = "prose_model.rs"]
mod model;
pub use model::{Block, Span, Style};

/// The blocks of `markdown`, top to bottom.
pub fn blocks(markdown: &str) -> Vec<Block> {
    let mut walk = Walk::default();
    for event in Parser::new_ext(&drawn::undraw(markdown), options()) {
        walk.event(event);
    }
    walk.flush();
    links::autolink(&mut walk.out);
    walk.out
}

fn options() -> Options {
    Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_TABLES
        | Options::ENABLE_GFM
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_MATH
}

#[derive(Default)]
struct Walk {
    out: Vec<Block>,
    cur: Option<Block>,
    style: Style,
    links: Vec<String>,
    /// Open lists, each with its next number (None for a bullet list).
    lists: Vec<Option<u64>>,
    list_opened: bool,
    quotes: u8,
    code: Option<(String, String)>,
    /// The table being read: its block and the row being filled.
    table: Option<(Block, Vec<Vec<Span>>)>,
    /// The open callout's kind.
    callout: Option<Callout>,
    /// Inside a footnote definition: its label until its first paragraph is kept.
    foot: Option<Option<String>>,
    /// Footnote paragraphs kept so far.
    feet: usize,
    /// The picture being read: its alt text so far.
    image: Option<Picture>,
}

impl Walk {
    fn event(&mut self, event: Event) {
        match event {
            Event::Start(Tag::Image { dest_url, .. }) if self.table.is_none() => {
                self.image(&dest_url)
            }
            Event::End(TagEnd::Image) => self.image_end(),
            Event::Text(t) if self.image.is_some() => self.alt(&t),
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) if self.code.is_some() => {
                if let Some((_, body)) = self.code.as_mut() {
                    body.push_str(&t);
                }
            }
            Event::Text(t) | Event::Html(t) | Event::InlineHtml(t) => self.push(&t, false),
            Event::Code(t) => self.push(&t, true),
            Event::InlineMath(t) => self.math(&t),
            Event::DisplayMath(t) => self.display(&t),
            Event::SoftBreak => self.push(" ", false),
            Event::HardBreak => self.push("\n", false),
            Event::TaskListMarker(done) => self.task(done),
            Event::FootnoteReference(label) => self.foot_ref(&label),
            Event::Rule => {
                self.flush();
                self.out.push(Block::Rule);
            }
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => {
                let fresh_item =
                    matches!(&self.cur, Some(Block::Item { spans, .. }) if spans.is_empty());
                if !fresh_item {
                    self.flush();
                    self.cur = Some(self.context_block());
                }
            }
            Tag::Heading { level, .. } => {
                self.flush();
                self.cur = Some(Block::Heading(level as u8, Vec::new()));
            }
            Tag::BlockQuote(Some(kind)) if self.callout.is_none() && self.quotes == 0 => {
                self.callout_start(kind);
            }
            Tag::FootnoteDefinition(label) => self.foot_start(&label),
            Tag::BlockQuote(_) => {
                self.flush();
                self.quotes += 1;
            }
            Tag::CodeBlock(kind) => {
                self.flush();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().unwrap_or("").into()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((lang, String::new()));
            }
            Tag::List(start) => {
                self.flush();
                self.lists.push(start);
                self.list_opened = self.lists.len() == 1;
            }
            Tag::Item => self.item(),
            Tag::Table(align) => self.table_start(align),
            Tag::TableHead | Tag::TableRow | Tag::TableCell => self.cur = None,
            Tag::Emphasis => self.style.italic = true,
            Tag::Strong => self.style.bold = true,
            Tag::Strikethrough => self.style.strike = true,
            Tag::Link { dest_url, .. } => {
                self.links.push(dest_url.to_string());
                self.style.link = Some(dest_url.to_string());
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item => self.flush(),
            TagEnd::TableCell => self.cell_end(),
            TagEnd::TableHead | TagEnd::TableRow => self.row_end(),
            TagEnd::Table => self.table_end(),
            TagEnd::BlockQuote(_) if self.quotes == 0 && self.callout.is_some() => {
                self.callout_end();
            }
            TagEnd::FootnoteDefinition => self.foot_end(),
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.quotes = self.quotes.saturating_sub(1);
            }
            TagEnd::CodeBlock => self.code_end(),
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
            }
            TagEnd::Emphasis => self.style.italic = false,
            TagEnd::Strong => self.style.bold = false,
            TagEnd::Strikethrough => self.style.strike = false,
            TagEnd::Link => {
                self.links.pop();
                self.style.link = self.links.last().cloned();
            }
            _ => {}
        }
    }

    fn push(&mut self, text: &str, code: bool) {
        if self.cur.is_none() {
            self.cur = Some(self.context_block());
        }
        let style = Style {
            code,
            ..self.style.clone()
        };
        let Some(spans) = self.cur.as_mut().and_then(spans_mut) else {
            return;
        };
        match spans.last_mut() {
            Some(last) if last.style == style => last.text.push_str(text),
            _ => spans.push(Span {
                text: text.into(),
                style,
            }),
        }
    }

    fn flush(&mut self) {
        let Some(block) = self.cur.take() else { return };
        let keep = match &block {
            Block::Item { marker, spans, .. } => *marker != Marker::None || !spans.is_empty(),
            Block::Para(s) | Block::Heading(_, s) | Block::Quote(_, s) => !s.is_empty(),
            Block::Callout { spans, head, .. } => *head || !spans.is_empty(),
            Block::Footnote { spans, .. } => !spans.is_empty(),
            _ => true,
        };
        if keep && matches!(block, Block::Footnote { .. }) {
            self.foot_kept();
        }
        if keep {
            self.out.push(block);
        }
    }
}

/// The blocks that are one text, their spans bound to `$s`: one pattern for both borrows below.
macro_rules! text_block {
    ($s:ident) => {
        Block::Para($s)
            | Block::Heading(_, $s)
            | Block::Quote(_, $s)
            | Block::Item { spans: $s, .. }
            | Block::Callout { spans: $s, .. }
            | Block::Footnote { spans: $s, .. }
    };
}

/// A block's spans, when it is one text.
pub fn spans_mut(block: &mut Block) -> Option<&mut Vec<Span>> {
    match block {
        text_block!(s) => Some(s),
        _ => None,
    }
}

/// A block's spans, to read.
pub fn spans_of(block: &Block) -> Option<&Vec<Span>> {
    match block {
        text_block!(s) => Some(s),
        _ => None,
    }
}

#[cfg(test)]
#[path = "prose_tests.rs"]
mod tests;
