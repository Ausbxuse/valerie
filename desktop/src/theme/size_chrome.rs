//! On-screen sizes of the window's chrome and smaller columns (the shell, window pips, minimap,
//! composer menus and tray, files column, rail tools, header git, browser and its address list,
//! the empty window), at the UI scale; `theme::size` re-exports them.

#![allow(non_snake_case)]

use super::size::*;

// Shell (shell/): the strip of sheets, their headers, the system bar.
pub fn STRIP_GAP() -> f32 {
    dp(10.0)
}
pub fn BAR_H() -> f32 {
    dp(28.0)
}
pub fn BAR_SIDE() -> f32 {
    dp(10.0)
}
pub fn BAR_GAP() -> f32 {
    dp(8.0)
}
pub fn BAR_TEXT() -> f32 {
    dp(10.5)
}
pub fn MODE_TEXT() -> f32 {
    dp(9.5)
}
/// The armed prefix's countdown under PRFX (iter-864's S2 bar, its foot S2 up the word's box).
pub fn PRFX_BAR() -> f32 {
    dp(2.0).max(1.0)
}
pub fn MODE_W() -> f32 {
    dp(30.0)
}
pub fn CAPSULE_H() -> f32 {
    dp(15.0)
}
pub fn CAPSULE_PAD() -> f32 {
    dp(5.0)
}
pub fn CAPSULE_RADIUS() -> f32 {
    super::size_panels::CHIP_RADIUS()
}
pub fn CAPSULE_TEXT() -> f32 {
    dp(10.0)
}
pub fn HEAD_ICON() -> f32 {
    dp(10.0)
}
pub fn HEAD_ICON_NUDGE() -> f32 {
    dp(0.5)
}

// Windows (shell/desks): the pips under a tile's monogram, one per column but the agent's; the
// close card.
pub fn MONO_GAP() -> f32 {
    dp(3.0)
}
pub fn PIP_W() -> f32 {
    dp(4.0)
}
pub fn PIP_H() -> f32 {
    dp(2.0)
}
pub fn PIP_GAP() -> f32 {
    dp(2.0)
}
pub fn ASK_W() -> f32 {
    dp(300.0)
}
pub fn ASK_PAD() -> f32 {
    dp(16.0)
}
pub fn ASK_GAP() -> f32 {
    dp(4.0)
}

// Minimap (shell/minimap, iter-864's widget4 N1): the window's name and its columns as blocks in a
// pill at the system bar's centre. iter-864 wrote these at UI scale 1 and drew them × 0.8, each
// rounded to half a px (`half(cp(x))`): its mockup px are in the comments. A block is MINI_H tall,
// MINI_W_PER_ASPECT mockup px per unit of its column's width over height, clamped, then scaled;
// the viewport frame sits MINI_FRAME_OUT out of the blocks on screen.
pub fn MINI_H() -> f32 {
    dp(11.0) // 14
}
pub const MINI_W_PER_ASPECT: f32 = 26.0; // mockup px, scaled in `blocks`
pub const MINI_MIN_W: f32 = 14.0; // mockup px
pub const MINI_MAX_W: f32 = 44.0; // mockup px
pub const MINI_GAP: f32 = 2.0; // mockup px
pub fn MINI_BLOCK_RADIUS() -> f32 {
    dp(3.0) // 4
}
pub fn MINI_GLYPH() -> f32 {
    dp(8.0) // 10
}
pub fn MINI_GLYPH_FITS() -> f32 {
    dp(11.0) // 10 + 2 × 2
}
pub fn MINI_PAD() -> f32 {
    dp(2.5) // 3
}
pub fn MINI_PILL_GAP() -> f32 {
    dp(5.0) // 6
}
pub fn MINI_PILL_RADIUS() -> f32 {
    dp(6.0) // 7.5
}
pub fn MINI_NAME_PAD() -> f32 {
    dp(4.0) // 5
}
pub fn MINI_HAIR_H() -> f32 {
    dp(9.5) // 12
}
pub const MINI_OFF_ALPHA: f32 = 0.5;
pub fn MINI_FRAME_OUT() -> f32 {
    dp(2.5) // air 2 + line 1.2
}
pub fn MINI_SLIVER() -> f32 {
    dp(1.5) // 2
}
pub fn MINI_SLIVER_IN() -> f32 {
    dp(2.5) // 3
}

// The composer's `@` and `/` menus (atmenu).
pub fn MENU_AT_W() -> f32 {
    cp(440.0)
}
pub fn MENU_SLASH_W() -> f32 {
    cp(500.0)
}
pub fn MENU_PAD() -> f32 {
    cp(6.0)
}
pub fn MENU_RADIUS() -> f32 {
    cp(15.0)
}
pub fn MENU_GAP() -> f32 {
    cp(8.0)
}
pub fn MENU_ROW_H() -> f32 {
    cp(38.0)
}
pub fn MENU_ROW_RADIUS() -> f32 {
    cp(7.5)
}
pub fn MENU_ROW_PAD() -> f32 {
    cp(12.0)
}
pub fn MENU_FONT() -> f32 {
    cp(15.0)
}
pub fn MENU_DETAIL() -> f32 {
    cp(13.5)
}
pub fn MENU_SECTION() -> f32 {
    cp(12.5)
}
pub fn MENU_ICON() -> f32 {
    cp(18.0)
}

// The files column (yazi): rows, the crumb, the preview.
pub fn FILES_ROW() -> f32 {
    cp(28.0)
}
pub fn FILES_FONT() -> f32 {
    cp(15.0)
}
pub fn FILES_META() -> f32 {
    cp(13.0)
}
pub fn FILES_GLYPH() -> f32 {
    cp(16.0)
}
pub fn FILES_GLYPH_W() -> f32 {
    cp(18.0)
}
pub fn FILES_PAD() -> f32 {
    cp(8.0)
}
pub fn FILES_CRUMB() -> f32 {
    cp(32.0)
}
pub fn FILES_ROW_RADIUS() -> f32 {
    cp(6.0)
}
pub fn FILES_PREVIEW_FONT() -> f32 {
    cp(13.0)
}
pub fn FILES_PREVIEW_LINE() -> f32 {
    cp(19.0)
}
/// The parent's and the list's shares of the column (the preview has the rest).
pub const FILES_PARENT_SHARE: f32 = 0.2;
pub const FILES_LIST_SHARE: f32 = 0.32;

// Composer tray, + button and model pill (agents/tray_el.rs, agents/plus_pill.rs).
pub fn TRAY_FONT() -> f32 {
    cp(13.0)
}
pub fn TRAY_LINE() -> f32 {
    cp(30.0)
}
pub fn TRAY_ROW() -> f32 {
    cp(22.0)
}
pub fn TRAY_ICON() -> f32 {
    cp(13.0)
}
pub fn TRAY_MAX() -> f32 {
    cp(160.0)
}
pub fn PLUS_ICON() -> f32 {
    cp(20.0)
}
pub fn PILL_ICON() -> f32 {
    cp(18.0)
}
pub fn PILL_W() -> f32 {
    cp(54.0)
}

// rail foot tools (shell/railtools.rs; iter-864 ui/rail.rs TOOL, TOOL_GAP)
pub fn RAIL_TOOL() -> f32 {
    dp(22.0)
}
pub fn RAIL_TOOL_GAP() -> f32 {
    dp(6.0)
}
pub fn RAIL_TOOL_ICON() -> f32 {
    dp(12.0)
}

// Column headers' git part (shell/bars.rs): the gap between branch and capsules, the branch icon.
pub fn GIT_GAP() -> f32 {
    dp(5.0)
}
pub fn GIT_ICON() -> f32 {
    dp(11.0)
}

// The browser column (browser/strip.rs, field.rs; iter-864 ui/bbar.rs tabs_el: icon × 0.8,
// radius × 0.3, letter × 0.65): its tab tiles, their row, find's gap.
pub fn BROWSER_TAB() -> f32 {
    dp(12.0)
}
pub fn BROWSER_TAB_RADIUS() -> f32 {
    dp(4.0)
}
pub fn BROWSER_TAB_LETTER() -> f32 {
    dp(8.0)
}
pub fn BROWSER_TAB_PAD() -> f32 {
    dp(4.0)
}
pub fn BROWSER_TAB_GAP() -> f32 {
    dp(3.0)
}
pub fn BROWSER_TAB_ROW() -> f32 {
    dp(22.0)
}
pub const BROWSER_TAB_SLOTS: usize = 9;
pub fn BROWSER_FIND_GAP() -> f32 {
    dp(6.0)
}

// The browser's address bar list (browser/addr_el.rs; iter-864 browser/addr.rs at the UI scale).
pub fn ADDR_ROW() -> f32 {
    cp(31.0)
}
pub fn ADDR_PAD() -> f32 {
    cp(4.0)
}
pub fn ADDR_X() -> f32 {
    cp(9.0)
}
pub fn ADDR_TILE() -> f32 {
    cp(18.0)
}
pub fn ADDR_TITLE_MAX() -> f32 {
    cp(255.0)
}

// The empty window's recent files (empty/view.rs).
pub fn EMPTY_W() -> f32 {
    cp(520.0)
}
pub fn EMPTY_LIFT() -> f32 {
    cp(96.0)
}

/// How far small text of size `small`, centred in a row beside text of size `beside`, goes down to
/// stand on the same baseline: Geist's baseline lies 0.35 of the size under its line's middle.
pub fn on_baseline(small: f32, beside: f32) -> f32 {
    0.35 * (beside - small)
}
