//! A reply's blocks (`prose::blocks`) drawn as gpui elements in iter-864's reply look: no box,
//! Geist 12.8/20.8, headings, lists, quotes, inline code on its ground, links, code cards, tables,
//! callouts and footnotes.
//!
//! API: `reply(markdown, theme, id, copied) -> AnyElement`; `code_card(lines, theme)` for step
//! bodies. A reply's code cards carry a round copy button in their top right corner (and Run
//! left of it on a one-line shell card).

use gpui::{
    AnyElement, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder,
    px,
};

use super::code_run;
use super::copy::{self, Copied};
use super::prose::{Block, Marker, gap};
use super::prose_text::{At, Sel, code_line, text_el};
use super::sel_units::{block_unit, code_lines};
use crate::fonts::{MONO, SANS};
use crate::syntax::Spans;
use crate::theme::Theme;
use crate::theme::size::{
    CARD_BUTTON, CODE_FONT, CODE_LINE, CODE_PAD_X, CODE_PAD_Y, CODE_RADIUS, GAP_PROSE, LIST_INDENT,
    LIST_MARKER, REPLY_FONT, REPLY_LINE, cp,
};
use disc::disc;

#[path = "prose_aside_el.rs"]
mod aside;
#[path = "prose_disc.rs"]
pub mod disc;
#[path = "prose_embed_el.rs"]
mod embed;
#[path = "prose_fig_el.rs"]
pub mod fig_el;
pub use embed::play;
#[path = "prose_image_el.rs"]
mod image;
pub use image::{Media, key as picture_key};
#[path = "prose_table_el.rs"]
mod table_el;
use table_el::table;
#[path = "prose_head_el.rs"]
mod head_el;
#[path = "prose_note_el.rs"]
pub mod note_el;
use head_el::{heading, quote};
#[path = "prose_reply_el.rs"]
mod reply_el;
pub use reply_el::reply;

/// A column in a reply's type.
fn page(theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .font_family(SANS)
        .text_size(px(REPLY_FONT()))
        .line_height(px(REPLY_LINE()))
        .text_color(theme.text)
}

/// The blocks in a column, block `i` drawn by `draw(i, its id)`.
fn blocks_col(
    blocks: &[Block],
    theme: &Theme,
    id: &str,
    media: &Media,
    draw: &dyn Fn(usize, String) -> AnyElement,
) -> AnyElement {
    let mut prev: Option<&Block> = None;
    let mut column = page(theme);
    let mut pics = Vec::new();
    for (i, block) in blocks.iter().enumerate() {
        if let Block::Image(p) = block {
            pics.push(p);
            continue;
        }
        let el = draw(i, format!("{id}-{i}"));
        column = column.child(div().mt(px(gap(prev, block))).child(el));
        prev = Some(block);
    }
    if !pics.is_empty() {
        let grid = image::thumbs(&pics, media, theme, id);
        column = column.child(
            div()
                .when(prev.is_some(), |d| d.mt(px(GAP_PROSE())))
                .child(grid),
        );
    }
    column.into_any_element()
}

/// A code block's card: its coloured lines (each selectable), the Run corner and the copy button.
fn code_block(
    lang: &str,
    lines: &[String],
    theme: &Theme,
    id: &str,
    copied: &Copied,
    at: At,
) -> AnyElement {
    let copy = copy::button(
        format!("copy-{id}"),
        lines.join("\n"),
        CARD_BUTTON(),
        copied,
        theme,
    )
    .absolute()
    .top(px(cp(4.0)))
    .right(px(cp(8.0)))
    .bg(theme.code_bg);
    let bases: Vec<usize> = code_lines(lines).into_iter().map(|l| l.0).collect();
    let line = |i: usize, text: &str, spans: Option<&Spans>| {
        let at = At {
            base: bases[i],
            ..at
        };
        code_line(text, spans, Some(at), theme)
    };
    // the block's ground from the copy button to its edge: a panned line never shows past it
    let edge = div()
        .absolute()
        .top(px(cp(4.0)))
        .right_0()
        .w(px(cp(8.0)))
        .h(px(CARD_BUTTON()))
        .bg(theme.code_bg);
    crate::syntax::card(lang, lines, (id, theme), line)
        .relative()
        .children(code_run::corner(lang, lines, id, theme))
        .child(edge)
        .child(copy)
        .into_any_element()
}

fn block_el(
    block: &Block,
    theme: &Theme,
    id: &str,
    copied: &Copied,
    (sel, ix, media): (&Sel, usize, &Media),
) -> AnyElement {
    let total = block_unit(ix, block).map_or(0, |u| u.text.len());
    let at = At {
        sel,
        unit: ix,
        base: 0,
        total,
    };
    let unit = Some(at);
    match block {
        Block::Para(spans) => text_el(spans, theme, id, unit),
        Block::Heading(level, spans) => heading(*level, text_el(spans, theme, id, unit)),
        Block::Item {
            depth,
            marker,
            spans,
            panel,
            ..
        } => {
            let text = text_el(spans, theme, id, unit);
            let li = item(*depth, marker, text, theme);
            match panel {
                Some((_, last)) => aside::callout((false, *last), li, theme),
                None => li,
            }
        }
        Block::Quote(depth, spans) => quote(*depth, text_el(spans, theme, id, unit), theme),
        Block::Meta(lines) => code_block("", lines, theme, id, copied, at),
        Block::Code { lang, lines } => code_block(lang, lines, theme, id, copied, at),
        Block::Rule => div().h(px(1.0)).bg(theme.rule).into_any_element(),
        Block::Image(p) => image::picture(p, media, theme, id),
        Block::Figure { kind, src } => {
            let lines: Vec<String> = src.lines().map(str::to_string).collect();
            let source = code_block(fig_el::lang(*kind), &lines, theme, id, copied, at);
            fig_el::block(*kind, src, theme, source)
        }
        Block::Table { align, head, rows } => table((align, false), head, rows, theme, id, at),
        Block::Callout {
            spans, head, last, ..
        } => {
            let text = text_el(&aside::title(spans, *head), theme, id, unit);
            aside::callout((*head, *last), text, theme)
        }
        Block::Footnote { spans, .. } => text_el(spans, theme, id, unit),
    }
}

/// A list item: the marker (a task's disc) at the end of a 26 px box, the text from 32, nested ones 32 further.
fn item(depth: u8, marker: &Marker, text: AnyElement, theme: &Theme) -> AnyElement {
    let indent = f32::from(depth.saturating_sub(1)) * LIST_INDENT();
    let (mark, number) = match marker {
        Marker::Bullet if depth > 1 => ("◦".to_string(), false),
        Marker::Bullet => ("•".to_string(), false),
        Marker::Number(n) => (format!("{n}."), true),
        Marker::None | Marker::Task(_) => (String::new(), false),
    };
    let mark = match marker {
        Marker::Task(done) => disc(*done, None, REPLY_FONT(), REPLY_LINE(), theme),
        _ => mark.into_any_element(),
    };
    div()
        .flex()
        .pl(px(indent))
        .child(
            div()
                .w(px(LIST_MARKER()))
                .flex_none()
                .flex()
                .justify_end()
                .pr(px(cp(5.1)))
                .when(number, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(mark),
        )
        .child(div().w(px(LIST_INDENT() - LIST_MARKER())).flex_none())
        .child(div().flex_1().min_w_0().child(text))
        .into_any_element()
}

/// A code block or a step's body: the code ground in a hairline ring, mono lines, no wrap.
pub fn code_card<S: AsRef<str>>(lines: &[S], theme: &Theme) -> Div {
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .py(px(CODE_PAD_Y()))
        .px(px(CODE_PAD_X()))
        .rounded(px(CODE_RADIUS()))
        .bg(theme.code_bg)
        .border_1()
        .border_color(theme.code_ring)
        .font_family(MONO)
        .text_size(px(CODE_FONT()))
        .line_height(px(CODE_LINE()))
        .text_color(theme.text)
        .font_weight(FontWeight::NORMAL)
        .children(lines.iter().map(|l| {
            let l = l.as_ref().replace('\t', "    ");
            let shown = if l.is_empty() { " ".to_string() } else { l };
            div().whitespace_nowrap().child(shown)
        }))
}
