//! A reply drawn block by block, each laid out only while it shows (`offscreen`).

use std::rc::Rc;

use gpui::{AnyElement, IntoElement, ParentElement, Styled};

use super::{Media, aside, block_el, blocks_col, page};
use crate::agents::copy::Copied;
use crate::agents::offscreen;
use crate::agents::prose::blocks;
use crate::agents::prose_text::Sel;
use crate::theme::Theme;

/// A reply as a column of blocks, each with its gap above. `id` keeps link click areas apart.
/// `sel`: the row's share of the mouse selection; `media`: where its pictures are (the agent's
/// folder on its host). Its task discs are plain (not clickable).
pub fn reply(
    markdown: &str,
    theme: &Theme,
    id: &str,
    copied: &Copied,
    (sel, media): (&Sel, &Media),
) -> AnyElement {
    let parsed = offscreen::parsed(id, markdown, |md| {
        let mut blocks = blocks(md);
        aside::plain_refs(&mut blocks);
        blocks
    });
    let look = crate::agents::kept_block::look(sel, copied, media);
    let own = Rc::new((theme.clone(), copied.clone(), sel.clone(), media.clone()));
    let draw = |i: usize, id: String| {
        let (own, from) = (own.clone(), parsed.clone());
        parsed.block((i, look), move || {
            let (theme, copied, sel, media) = &*own;
            let el = block_el(&from.blocks[i], theme, &id, copied, (sel, i, media));
            page(theme).w_full().child(el).into_any_element()
        })
    };
    blocks_col(&parsed.blocks, theme, id, media, &draw)
}
