//! The space between two blocks of a reply or note, in iter-864's rhythm.

use super::Block;
use crate::theme::size::cp;

/// The space above `cur` (iter-864's `block_gap`): p+p 16, headings 16 above and 8 under,
/// lists 0 between items (8 between two lists), code 16 above and 4 under, quote 8 under, a rule 28 each side, a picture or figure 16.
pub fn gap(prev: Option<&Block>, cur: &Block) -> f32 {
    use Block::{Callout, Code, Figure, Footnote, Heading, Image, Item, Para, Quote, Rule, Table};
    let css = match (prev, cur) {
        (None, _) => 0.0,
        (Some(Callout { last: false, .. }), _) => 0.0,
        (
            Some(Item {
                panel: Some((_, false)),
                ..
            }),
            _,
        ) => 0.0,
        (Some(_), Callout { .. } | Footnote { first: true, .. }) => 16.0,
        (Some(Callout { .. }), _) => 16.0,
        (Some(Footnote { .. }), Footnote { .. }) => 4.0,
        (Some(Rule), _) | (Some(_), Rule) => 28.0,
        (Some(Image(_)), _) | (Some(_), Image(_)) => 16.0,
        (Some(Figure { .. }), _) | (Some(_), Figure { .. }) => 16.0,
        (Some(Item { .. }), Item { first: true, .. }) => 8.0,
        (Some(Item { .. }), Item { .. }) => 0.0,
        (Some(_), Code { .. } | Table { .. }) => 16.0,
        (Some(Table { .. }), _) => 16.0,
        (Some(Code { .. }), _) => 4.0,
        (Some(Heading(..)), Para(_)) => 8.0,
        (Some(Heading(..)), _) => 4.0,
        (Some(_), Heading(..)) => 16.0,
        (Some(Para(_)), Para(_)) => 16.0,
        (Some(Quote(..)), Quote(..)) => 0.0,
        (Some(Quote(..)), _) => 8.0,
        (Some(Item { .. }), Quote(..)) => 0.0,
        (Some(Item { .. }), _) => 8.0,
        _ => 4.0,
    };
    cp(css)
}
