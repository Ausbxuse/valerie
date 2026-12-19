//! The completion's docs and signature panels drawn (iter-864's doc_panel): blink's lines with its highlights, code lines in the mono face, prose in the UI face wrapped to the docs' 250 px column, the signature's rule.

use gpui::{
    Div, FontStyle, FontWeight, HighlightStyle, Hsla, SharedString, StyledText, div, prelude::*,
    px, rgb,
};

use super::cmp::Doc;
use super::cmp_el::surface;
use super::cmp_text::{line_spans, prose, wrap};
use crate::fonts;
use crate::theme::decor::{self as dc, Pal};
use crate::theme::{Theme, size as sz};

enum DocRow {
    Rule,
    Text(String, Vec<(std::ops::Range<usize>, HighlightStyle)>, bool),
}

fn highlight(s: &super::cmp::Span) -> HighlightStyle {
    HighlightStyle {
        color: s.fg.map(|c| Hsla::from(rgb(c))),
        font_weight: s.bold.then_some(FontWeight::BOLD),
        font_style: s.italic.then_some(FontStyle::Italic),
        ..Default::default()
    }
}

fn doc_rows(d: &Doc, cols: usize, max: usize) -> Vec<DocRow> {
    let mut rows = Vec::new();
    for (i, raw) in d.lines.iter().enumerate().skip(d.top) {
        if rows.len() >= max {
            break;
        }
        let line = raw.replace('\t', "    ");
        if d.sep == Some(i) && line.trim().is_empty() {
            rows.push(DocRow::Rule);
            continue;
        }
        let code = d.code.contains(&i) || d.sep.is_some_and(|s| i < s);
        let spans = d.spans.iter().filter(|s| s.line == i);
        let hl = if line.len() == raw.len() {
            line_spans(&line, spans)
                .into_iter()
                .map(|(r, s)| (r, highlight(s)))
                .collect()
        } else {
            Vec::new()
        };
        if code || (line.chars().count() <= cols && prose(&line) == line) {
            rows.push(DocRow::Text(line, hl, code));
        } else {
            let wrapped = wrap(&prose(&line), cols);
            rows.extend(
                wrapped
                    .into_iter()
                    .map(|r| DocRow::Text(r, Vec::new(), false)),
            );
        }
    }
    rows.truncate(max);
    rows
}

/// A docs or signature panel and its size: `fixed` is the docs' 250 px column (prose wraps to
/// it); otherwise as wide as its text, to 64 columns.
pub fn doc(d: &Doc, cw: f32, max: usize, fixed: bool, t: &Theme) -> (f32, f32, Div) {
    let (lh, pad) = (dc::CMP().docs_line, dc::CMP().docs_pad);
    let cw = cw * dc::CMP().docs_code / sz::EDIT_FONT();
    let cols = if fixed {
        (((dc::CMP().docs_w - 2.0 * pad) / cw).floor() as usize).max(12)
    } else {
        64
    };
    let rows = doc_rows(d, cols, max);
    let widest = rows.iter().map(|r| match r {
        DocRow::Text(t, ..) => t.chars().count(),
        DocRow::Rule => 0,
    });
    let w = match fixed {
        true => dc::CMP().docs_w,
        false => (widest.max().unwrap_or(0).clamp(12, 64) as f32 * cw + 2.0 * pad + 2.0).ceil(),
    };
    let h = rows.len() as f32 * lh + 2.0 * pad + 2.0;
    let edge = Pal::of(t).card_edge;
    let line = |r: DocRow| match r {
        DocRow::Rule => div()
            .h(px(lh))
            .flex()
            .items_center()
            .child(div().w_full().h(px(1.0)).bg(edge)),
        DocRow::Text(text, hl, code) => {
            let text = if text.is_empty() {
                " ".to_owned()
            } else {
                text
            };
            let el = div().h(px(lh)).overflow_hidden();
            let el = el.text_color(if code { Pal::of(t).num_cur } else { t.text_2 });
            let el = el.when(!code, |d| {
                d.font_family(fonts::SANS)
                    .text_size(px(dc::CMP().docs_prose))
            });
            el.child(StyledText::new(SharedString::from(text)).with_highlights(hl))
        }
    };
    let col = div()
        .absolute()
        .top(px(pad))
        .left(px(pad))
        .right(px(pad))
        .flex()
        .flex_col();
    let el = surface(t)
        .w(px(w))
        .h(px(h))
        .font_family(fonts::MONO)
        .text_size(px(dc::CMP().docs_code))
        .line_height(px(lh))
        .whitespace_nowrap()
        .child(col.children(rows.into_iter().map(line)));
    (w, h, el)
}
