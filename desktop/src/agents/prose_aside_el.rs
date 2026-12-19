//! What a callout and a footnote share or differ in between a note and a reply (iter-864's looks):
//! a callout's colour for its note's panel, a reply's row as a quote (its title in capitals), a
//! note's footnote paragraph, a reply's plain references.

use gpui::{
    AnyElement, FontWeight, Hsla, IntoElement, ParentElement, Styled, div, prelude::FluentBuilder,
    px,
};

use super::super::prose::{Block, Callout, Span};
use crate::theme::Theme;
use crate::theme::size::{
    FOOT_FONT, FOOT_LABEL, FOOT_LINE, FOOT_RULE, QUOTE_INSET, QUOTE_RULE, cp,
};

/// A kind's colour (GitHub's, never the accent).
pub fn colour(kind: Callout, theme: &Theme) -> Hsla {
    match kind {
        Callout::Note | Callout::Tip => theme.blue,
        Callout::Important => theme.purple,
        Callout::Warning | Callout::Caution => theme.yellow,
    }
}

/// A reply's footnote references as iter-864's replies showed them: plain, "maths1".
pub fn plain_refs(blocks: &mut [Block]) {
    let plain = |spans: &mut Vec<Span>| {
        for s in spans.iter_mut().filter(|s| s.style.foot) {
            s.style.foot = false;
            s.text = s.text.chars().map(unsup).collect();
        }
    };
    for b in blocks {
        match b {
            Block::Para(s) | Block::Heading(_, s) | Block::Quote(_, s) => plain(s),
            Block::Item { spans, .. } | Block::Callout { spans, .. } => plain(spans),
            Block::Footnote { spans, .. } => plain(spans),
            Block::Table { head, rows, .. } => head
                .iter_mut()
                .chain(rows.iter_mut().flatten())
                .for_each(plain),
            _ => {}
        }
    }
}

/// A superscript digit as its plain one.
fn unsup(c: char) -> char {
    match "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|d| d == c) {
        Some(i) => char::from(b'0' + i as u8),
        None => c,
    }
}

/// A callout row's spans; a reply's title (`upper`) in capitals, as iter-864's replies showed it.
pub fn title(spans: &[Span], upper: bool) -> Vec<Span> {
    let up = |s: &Span| Span {
        text: if upper {
            s.text.to_uppercase()
        } else {
            s.text.clone()
        },
        ..s.clone()
    };
    spans.iter().map(up).collect()
}

/// A reply's callout row as iter-864 drew it: a quote's (4 px rule, text 24 in, on 24), 8 above
/// its first row and 12 under its last.
pub fn callout((head, last): (bool, bool), text: AnyElement, theme: &Theme) -> AnyElement {
    div()
        .when(head, |d| d.pt(px(cp(8.0))))
        .when(last, |d| d.pb(px(cp(12.0))))
        .line_height(px(cp(24.0)))
        .child(
            div()
                .pl(px(QUOTE_INSET()))
                .border_l(px(QUOTE_RULE()))
                .border_color(theme.rule)
                .child(text),
        )
        .into_any_element()
}

/// A note's footnote paragraph: its label (on a definition's first) left of the text, both small
/// and muted; the document's first sits under a short rule.
pub fn footnote(
    (label, first): (Option<&str>, bool),
    text: AnyElement,
    theme: &Theme,
) -> AnyElement {
    let rule = div()
        .w(px(FOOT_RULE()))
        .h(px(1.0))
        .mb(px(cp(14.0)))
        .bg(theme.text_3);
    div()
        .flex()
        .flex_col()
        .text_size(px(FOOT_FONT()))
        .line_height(px(FOOT_LINE()))
        .text_color(theme.text_2)
        .when(first, |d| d.child(rule))
        .child(
            div()
                .flex()
                .child(
                    div()
                        .w(px(FOOT_LABEL()))
                        .flex_none()
                        .font_weight(FontWeight::SEMIBOLD)
                        .children(label.map(|l| format!("{l}."))),
                )
                .child(div().flex_1().min_w_0().child(text)),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::super::super::prose::{Block, blocks};
    use super::plain_refs;

    #[test]
    fn a_replys_references_are_plain() {
        let mut b = blocks("the maths[^1].\n\n[^1]: Critical damping.");
        plain_refs(&mut b);
        let Block::Para(spans) = &b[0] else { panic!() };
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(text, "the maths1.");
        assert!(spans.iter().all(|s| !s.style.foot));
    }
}
