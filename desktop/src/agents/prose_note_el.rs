//! A note's blocks in iter-864's editor look: a row per source line, the space between two blocks
//! only where the source leaves a blank line, a list's text after its marker's own columns (so a
//! marker showing as typed moves nothing), code on a borderless surface reaching past the text.

use std::rc::Rc;

use gpui::{
    AnyElement, Div, FontWeight, HighlightStyle, IntoElement, ParentElement, Pixels, Styled, div,
    prelude::FluentBuilder, px,
};

use super::super::copy::Copied;
use super::super::prose::{Block, Callout, Marker};
use super::super::prose_text::{At, Sel, code_line, text_el};
use super::super::sel_units::{block_unit, code_lines};
use super::aside::{colour, footnote};
use super::table_el::table;
use super::{Media, block_el, disc::disc};
use crate::fonts::MONO;
use crate::theme::Theme;
use crate::theme::decor::note_code;
use crate::theme::size::{
    CALLOUT_PAD_X, CALLOUT_PAD_Y, CODE_RADIUS, NOTE_CODE, NOTE_CODE_OUT, NOTE_CODE_PAD, NOTE_H,
    NOTE_QUOTE, NOTE_QUOTE_RULE, REPLY_FONT, REPLY_LINE,
};

#[path = "prose_note_place.rs"]
mod note_place;
use note_place::Prefix;
pub use note_place::Src;

/// A note to draw: its blocks (its caret's one as the editor changed it) and what they are drawn
/// with: a task disc's click a `TaskClicked`, its texts' places in `sel` (the caret's hit test)
/// with the visual selection on them, its pictures found from `media`.
pub struct Note {
    pub blocks: Vec<Rc<Block>>,
    pub src: Src,
    pub theme: Theme,
    pub copied: Copied,
    pub sel: Sel,
    pub media: Media,
}

/// The blocks drawn as one row: each its own, a callout's all on its panel (first, past the last).
pub fn rows(blocks: &[Rc<Block>]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(blocks.len());
    let mut open = false;
    for (i, block) in blocks.iter().enumerate() {
        let kind = panel(block);
        match out.last_mut() {
            Some(row) if open && kind.is_some() => row.1 = i + 1,
            _ => out.push((i, i + 1)),
        }
        open = kind.is_some_and(|(_, last)| !last);
    }
    out
}

impl Note {
    /// The row of blocks `from..to`, the space above it with it.
    pub fn row(&self, (from, to): (usize, usize)) -> AnyElement {
        let column = super::page(&self.theme).w_full();
        let above = |i| px(self.src.above(&self.blocks, i));
        let Some((kind, _)) = panel(&self.blocks[from]) else {
            let el = div().mt(above(from)).child(self.block(from));
            return column.child(el).into_any_element();
        };
        // a callout's rows go on one panel: a seam would show between two tints
        let first = callout(kind, above(from), &self.theme).child(self.block(from));
        let rest = (from + 1..to).map(|i| div().mt(above(i)).child(self.block(i)));
        column.child(first.children(rest)).into_any_element()
    }

    fn block(&self, i: usize) -> AnyElement {
        let (block, theme) = (&self.blocks[i], &self.theme);
        let id = format!("note-{i}");
        let total = block_unit(i, block).map_or(0, |u| u.text.len());
        let at = At {
            sel: &self.sel,
            unit: i,
            base: 0,
            total,
        };
        own(block, &id, at, self.src.prefix(i), theme).unwrap_or_else(|| {
            block_el(block, theme, &id, &self.copied, (&self.sel, i, &self.media))
        })
    }

    /// A row's height `laid` out, its rounding to the pixel undone where its lines are even
    /// (rounded ones would add up to another place further down).
    pub fn exact(&self, (from, to): (usize, usize), laid: f32) -> f32 {
        let line = match &*self.blocks[from] {
            _ if to > from + 1 => return laid,
            Block::Para(_) | Block::Item { panel: None, .. } | Block::Quote(..) => REPLY_LINE(),
            Block::Heading(level, _) => NOTE_H(*level).1,
            _ => return laid,
        };
        let above = self.src.above(&self.blocks, from);
        let even = above + ((laid - above) / line).round() * line;
        if (even - laid).abs() < 1.0 {
            even
        } else {
            laid
        }
    }
}

/// A block a note draws in its own way; none for those it shares with a reply.
fn own(block: &Block, id: &str, at: At, prefix: Prefix, theme: &Theme) -> Option<AnyElement> {
    Some(match block {
        Block::Heading(level, spans) => {
            let (size, line) = NOTE_H(*level);
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(size))
                .line_height(px(line))
                .child(text_el(spans, theme, id, Some(at)))
                .into_any_element()
        }
        Block::Item { marker, spans, .. } => {
            let text = text_el(spans, theme, id, Some(at));
            item(marker, text, prefix, at.unit, theme)
        }
        Block::Quote(depth, spans) => {
            let text = text_el(spans, theme, id, Some(at));
            quote(*depth, text, theme)
        }
        Block::Callout { spans, .. } => text_el(spans, theme, id, Some(at)),
        Block::Footnote {
            label,
            first,
            spans,
        } => {
            let text = text_el(spans, theme, id, Some(at));
            footnote((label.as_deref(), *first), text, theme)
        }
        Block::Meta(lines) => code_rows("", lines, at, theme).into_any_element(),
        Block::Code { lang, lines } => code_rows(lang, lines, at, theme)
            .mx(px(-NOTE_CODE_OUT()))
            .px(px(NOTE_CODE_PAD()))
            .py(px((REPLY_LINE() * 0.5).round()))
            .rounded(px(CODE_RADIUS()))
            .bg(theme.code_bg)
            .into_any_element(),
        Block::Table { align, head, rows } => table((align, true), head, rows, theme, id, at),
        Block::Rule => div()
            .h(px(REPLY_LINE()))
            .flex()
            .items_center()
            .child(div().h(px(1.0)).w_full().bg(theme.rule))
            .into_any_element(),
        _ => return None,
    })
}

/// Code lines, each selectable, wrapped like the note's text.
fn code_rows(lang: &str, lines: &[String], at: At, theme: &Theme) -> Div {
    let spans = crate::syntax::spans(lang, lines, theme.dark);
    let line = |(i, (base, text)): (usize, (usize, String))| {
        // in their colours only: Maple's slanted words are another shape
        let spans = spans.as_ref().and_then(|s| s.get(i)).map(|s| {
            let upright = |(r, h): &(_, HighlightStyle)| {
                let font_style = None;
                (Clone::clone(r), HighlightStyle { font_style, ..*h })
            };
            s.iter().map(upright).collect()
        });
        code_line(&text, spans.as_ref(), Some(At { base, ..at }), theme)
    };
    let (size, height) = NOTE_CODE();
    div()
        .font_family(MONO)
        .text_size(px(size))
        .line_height(px(height))
        .text_color(note_code(theme))
        .children(code_lines(lines).into_iter().enumerate().map(line))
}

/// A quote's text in from a rule in ink per level, at 78 %.
fn quote(depth: u8, text: AnyElement, theme: &Theme) -> AnyElement {
    let bar = |inner: AnyElement| {
        div()
            .border_l(px(NOTE_QUOTE_RULE))
            .border_color(theme.accent)
            .pl(px(NOTE_QUOTE() - NOTE_QUOTE_RULE))
            .child(inner)
            .into_any_element()
    };
    let nested = (0..depth.max(1)).fold(text, |inner, _| bar(inner));
    div()
        .text_color(theme.text.opacity(0.78))
        .child(nested)
        .into_any_element()
}

/// A list item: its dot, disc or number over its marker's columns, the text after them; a done
/// task's text muted.
fn item(marker: &Marker, text: AnyElement, at: Prefix, block: usize, theme: &Theme) -> AnyElement {
    let em = REPLY_FONT();
    let line = REPLY_LINE();
    let over = |w: f32, el: AnyElement| {
        let x = at.mark - w / 2.0;
        Some(div().absolute().top_0().left(px(x)).child(el))
    };
    let mark = match marker {
        Marker::Bullet => {
            let d = 0.3 * em;
            let dot = div().size(px(d)).rounded_full().bg(theme.text_2);
            let row = div().h(px(line)).flex().items_center().child(dot);
            over(d, row.into_any_element())
        }
        Marker::Task(done) => over(em.round(), disc(*done, Some(block), em, line, theme)),
        Marker::Number(n) => {
            let n = div().text_color(theme.text_2).child(format!("{n}."));
            Some(div().absolute().top_0().left(px(at.start)).child(n))
        }
        Marker::None => None,
    };
    let done = matches!(marker, Marker::Task(true));
    div()
        .relative()
        .pl(px(at.text))
        .when(done, |d| d.text_color(theme.text_3))
        .child(text)
        .children(mark)
        .into_any_element()
}

/// The callout a block is in: its kind, and whether the block closes it.
fn panel(block: &Block) -> Option<(Callout, bool)> {
    match block {
        Block::Callout { kind, last, .. } => Some((*kind, *last)),
        Block::Item { panel, .. } => *panel,
        _ => None,
    }
}

/// A callout's tinted panel, for its rows.
fn callout(kind: Callout, above: Pixels, theme: &Theme) -> Div {
    div()
        .mt(above)
        .px(px(CALLOUT_PAD_X()))
        .py(px(CALLOUT_PAD_Y()))
        .rounded(px(CODE_RADIUS()))
        .bg(colour(kind, theme).opacity(0.08))
}
