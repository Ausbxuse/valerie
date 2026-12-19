//! The sizes of a rendered note (iter-864's md steps) and of its caret and marks, and of the editor's command card.

#![allow(non_snake_case)]

use super::size::{BAR_H, EDIT_LINE, cp, dp};

/// A heading's size and line, by level.
pub fn NOTE_H(level: u8) -> (f32, f32) {
    match level {
        1 => (dp(19.0), dp(26.0)),
        2 => (dp(15.5), dp(22.0)),
        _ => (dp(12.75), dp(21.0)),
    }
}
pub fn NOTE_CODE() -> (f32, f32) {
    (dp(11.0), dp(18.0))
}
pub fn NOTE_TABLE() -> (f32, f32) {
    (dp(12.0), dp(19.0))
}
/// A code surface's inset, and how far it reaches past the text either side.
pub fn NOTE_CODE_PAD() -> f32 {
    dp(14.0)
}
pub fn NOTE_CODE_OUT() -> f32 {
    dp(6.0)
}
/// A quote's text in from its rule's left edge, and the rule.
pub fn NOTE_QUOTE() -> f32 {
    dp(17.0)
}
/// Inline code's chip in a note, for code at `size`: its reach over and under the baseline less
/// the chip's own (`CODE_CHIP`), and the room beside it.
pub fn NOTE_CHIP(size: f32) -> (f32, f32, f32) {
    let own = super::size::CODE_CHIP().1;
    (
        size * 0.72 + dp(3.0) - own,
        size * 0.22 + dp(1.0) - own,
        dp(4.0),
    )
}
pub const NOTE_QUOTE_RULE: f32 = 3.0;
/// Markdown marks shown at a note's caret: their share of the text's size and their alpha.
pub const MARK_SIZE: f32 = 0.82;
pub const MARK_FADE: f32 = 0.45;
/// A note's caret: its share of the row's height, and a block's alpha over the text.
pub const NOTE_CARET: f32 = 0.765;
pub const NOTE_CARET_FADE: f32 = 0.42;
/// A note's error dot in the margin, and how far down its row a diagnostic's wave runs.
pub const NOTE_DIAG_DOT: f32 = 5.0;
pub const NOTE_WAVE_Y: f32 = 0.82;
/// A note's media embeds (iter-864's): a video's play pill's height and inset from the still's
/// corner, the play and pause glyphs' height, the stills' corners, a PDF's page's width.
pub fn EMBED_PILL() -> (f32, f32) {
    (dp(28.0), dp(10.0))
}
pub fn EMBED_GLYPH() -> f32 {
    dp(12.0)
}
pub fn EMBED_RADIUS() -> f32 {
    dp(6.0)
}
pub fn EMBED_PAGE_W() -> f32 {
    dp(36.0)
}
/// The editor's command card: its text's inset from its sides, its height (one editor line and
/// room round it), its least margin from the page's sides, and its foot's height over the
/// page's (clear of a note's facts row).
pub fn CMD_CARD_PAD() -> f32 {
    cp(16.0)
}
pub fn CMD_CARD_H() -> f32 {
    EDIT_LINE() + cp(24.0)
}
pub fn CMD_CARD_MARGIN() -> f32 {
    cp(8.0)
}
pub fn CMD_CARD_LIFT() -> f32 {
    BAR_H() + cp(4.0)
}
