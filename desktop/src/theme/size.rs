//! On-screen sizes in px (`px(size::X())`): the daily app's CSS sizes × the UI scale (0.8 by
//! default), read again after each config change so every size follows it live.

#![allow(non_snake_case)] // sizes are functions of the scale, named as the constants were

use std::sync::atomic::{AtomicU32, Ordering};

/// iter-864's default scale: the user's Firefox size (`devPixelsPerPx` 1.6 on a 2x screen).
pub const DEFAULT_SCALE: f32 = 0.8;

/// The scale's bits; 0 until read (again after each config change).
static SCALE: AtomicU32 = AtomicU32::new(0);

/// The UI scale now: `VALERIE_UI_SCALE`, else config.toml's `[ui] scale`; 0.75-1.5.
pub fn scale() -> f32 {
    let bits = SCALE.load(Ordering::Relaxed);
    if bits != 0 {
        return f32::from_bits(bits);
    }
    let env = std::env::var("VALERIE_UI_SCALE").ok();
    let k = env.and_then(|s| s.trim().parse::<f32>().ok());
    let k = k.or_else(|| crate::config::number("ui", "scale"));
    let k = k.filter(|k| k.is_finite() && !cfg!(test));
    let k = k.map_or(DEFAULT_SCALE, |k| k.clamp(0.75, 1.5));
    SCALE.store(k.to_bits(), Ordering::Relaxed);
    k
}

/// The config changed: the next size reads the scale again.
pub fn rescale() {
    SCALE.store(0, Ordering::Relaxed);
}

/// A CSS length at the UI scale, as the old `cp()`.
pub fn cp(css: f32) -> f32 {
    css * scale()
}

/// A length written in px at the default scale, at the scale now.
pub fn dp(px: f32) -> f32 {
    px * scale() / DEFAULT_SCALE
}

// Rail: one tile per agent.
pub fn RAIL_W() -> f32 {
    dp(44.0)
}
pub fn TILE() -> f32 {
    dp(34.0)
}
pub fn TILE_RADIUS() -> f32 {
    dp(8.0)
}
pub fn TILE_GAP() -> f32 {
    dp(6.0)
}
pub fn TILE_X() -> f32 {
    dp(10.0)
}
pub fn TILE_FONT() -> f32 {
    dp(10.0)
}
pub const TILE_FILL: f32 = 0.055;
pub const TILE_FILL_HOVER: f32 = 0.09;
pub fn DOT() -> f32 {
    dp(7.0)
}
pub fn DOT_RING() -> f32 {
    dp(2.0)
}
/// How far the ringed dot reaches past its tile's top and right edges (iter-864: 1 + ring).
pub fn DOT_OVER() -> f32 {
    dp(1.0) + DOT_RING()
}

// Sheet: the rounded agent column on the backdrop.
pub fn SHEET_RADIUS() -> f32 {
    dp(18.0)
}
pub fn SHEET_MARGIN() -> f32 {
    dp(10.0)
}
pub fn SHEET_HEADER() -> f32 {
    dp(28.0)
}
/// The focused header's hairline.
pub const HAIRLINE: f32 = 1.0;

// Text column, shared by thread, steps and composer.
pub fn COLUMN_MAX() -> f32 {
    dp(614.0)
}
pub fn COLUMN_GUTTER() -> f32 {
    dp(13.0)
}

// Thread.
pub fn THREAD_TOP() -> f32 {
    cp(16.0)
}
pub fn THREAD_UNDER_COMPOSER() -> f32 {
    dp(32.0)
}
pub fn GAP_TO_USER() -> f32 {
    cp(57.0)
}
pub fn GAP_AFTER_USER() -> f32 {
    cp(40.0)
}
pub fn GAP_PROSE() -> f32 {
    cp(16.0)
}

// User bubble.
pub const BUBBLE_SHARE: f32 = 0.7;
pub fn BUBBLE_PAD_X() -> f32 {
    cp(16.0)
}
pub fn BUBBLE_PAD_Y() -> f32 {
    cp(10.0)
}
pub fn BUBBLE_RADIUS() -> f32 {
    cp(15.0)
}
pub fn BUBBLE_FONT() -> f32 {
    cp(16.0)
}
pub fn BUBBLE_LINE() -> f32 {
    cp(24.0)
}

// Reply prose.
pub fn REPLY_FONT() -> f32 {
    cp(16.0)
}
pub fn REPLY_LINE() -> f32 {
    cp(26.0)
}
pub fn H1() -> (f32, f32) {
    (cp(24.0), cp(32.0))
}
pub fn H2() -> (f32, f32) {
    (cp(20.0), cp(28.0))
}
pub fn H3() -> (f32, f32) {
    (cp(18.0), cp(28.0))
}
pub fn LIST_MARKER() -> f32 {
    cp(26.0)
}
pub fn LIST_INDENT() -> f32 {
    cp(32.0)
}
pub fn QUOTE_RULE() -> f32 {
    cp(4.0)
}
pub fn QUOTE_INSET() -> f32 {
    cp(24.0)
}

// Code card.
pub fn CODE_RADIUS() -> f32 {
    cp(15.0)
}
pub fn CODE_PAD_Y() -> f32 {
    cp(12.0)
}
pub fn CODE_PAD_X() -> f32 {
    cp(20.0)
}
pub fn CODE_FONT() -> f32 {
    cp(12.25)
}
pub fn CODE_LINE() -> f32 {
    cp(20.0)
}

// Steps.
pub fn STEP_H() -> f32 {
    cp(32.0)
}
pub fn STEP_FONT() -> f32 {
    cp(16.0)
}
pub fn STEP_LINE() -> f32 {
    cp(24.0)
}
pub fn STEP_MONO() -> f32 {
    cp(14.0)
}
pub fn STEP_ICON() -> f32 {
    cp(16.0)
}
pub fn STEP_PAD() -> f32 {
    cp(8.0)
}
pub fn STEP_RADIUS() -> f32 {
    cp(7.5)
}
pub fn CHEVRON() -> f32 {
    cp(16.0)
}

// Scroll.

// Composer.
pub fn COMPOSER_RADIUS() -> f32 {
    cp(22.5)
}
pub fn COMPOSER_GAP_BELOW() -> f32 {
    cp(16.0)
}
pub fn COMPOSER_TOP() -> f32 {
    cp(8.0)
}
pub fn COMPOSER_H() -> f32 {
    cp(52.0)
}
pub fn COMPOSER_PAD() -> f32 {
    cp(8.0)
}
pub fn COMPOSER_FONT() -> f32 {
    cp(16.0)
}
pub fn COMPOSER_LINE() -> f32 {
    cp(26.0)
}
pub fn COMPOSER_INSET_2ROW() -> f32 {
    cp(18.0)
}
pub fn COMPOSER_TOP_2ROW() -> f32 {
    cp(14.5)
}
pub fn SEND() -> f32 {
    cp(36.0)
}
pub fn SEND_ICON() -> f32 {
    cp(16.0)
}

pub const ICON_STROKE: f32 = 1.75;

// Agents conversation (agents/): the ↓ button, copy buttons, notes, the question, diffs, stop.
pub fn TO_BOTTOM() -> f32 {
    cp(32.0)
}
pub fn TO_BOTTOM_ICON() -> f32 {
    cp(20.0)
}
pub fn TO_BOTTOM_ABOVE() -> f32 {
    cp(6.0)
}
pub fn COPY_BUTTON() -> f32 {
    cp(32.0)
}
pub fn COPY_ICON() -> f32 {
    cp(20.0)
}
/// Under a sent bubble: 4 above its copy button.
pub fn COPY_ROW() -> f32 {
    cp(36.0)
}
pub fn CARD_BUTTON() -> f32 {
    cp(36.0)
}
pub fn CARD_HEAD_FONT() -> f32 {
    cp(14.0)
}
pub fn CAPTION() -> (f32, f32) {
    (dp(8.75), dp(11.25))
}
pub fn SMALL() -> (f32, f32) {
    (dp(9.5), dp(12.75))
}
pub fn STOP_SQUARE() -> f32 {
    cp(12.0)
}
pub fn STOP_RADIUS() -> f32 {
    cp(2.0)
}
pub fn ASK_ROW_RADIUS() -> f32 {
    cp(15.0)
}
pub fn ASK_MARK_W() -> f32 {
    cp(16.0)
}
pub fn DIFF_SIGN() -> f32 {
    dp(14.0)
}

// The feature columns' sizes (todo, terminal, picker, editor, sheets, status, windows…).
pub use super::size_chrome::*;
pub use super::size_status::*;
pub use super::size_tools::*;
// The overlays and smaller parts (keys panel, windows overview, Markdown extras, system bar…).
pub use super::size_note::*;
pub use super::size_panels::*;
