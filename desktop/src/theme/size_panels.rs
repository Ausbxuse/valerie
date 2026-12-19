//! On-screen sizes of the overlays and smaller parts (keys panel, windows overview, remote note,
//! Markdown extras, system bar tabs, views chooser, unsaved dot, a turn's foot), at the UI scale;
//! `theme::size` re-exports them.

#![allow(non_snake_case)]

use super::size::*;

// The keys panel (F1): iter-864's mockup lengths, written at its 1.1 overlay scale.
pub fn kp(css: f32) -> f32 {
    cp(css / 1.1)
}
pub fn KEYS_W() -> f32 {
    kp(500.0)
}
pub fn KEYS_HEAD() -> f32 {
    kp(50.0)
}
pub fn KEYS_X() -> f32 {
    kp(20.0)
}
pub fn KEYS_ROW() -> f32 {
    kp(32.0)
}
pub fn KEYS_FONT() -> (f32, f32) {
    (kp(14.0), kp(20.0))
}
pub fn KEYS_TITLE() -> f32 {
    kp(16.0)
}
pub fn KEYS_SMALL() -> f32 {
    kp(13.0)
}
pub fn KEYS_GROUP() -> f32 {
    kp(12.5)
}
pub fn KEYCAP() -> f32 {
    kp(22.0)
}
pub fn KEYCAP_X() -> f32 {
    kp(6.0)
}
pub fn KEYCAP_GAP() -> f32 {
    kp(4.0)
}
pub fn KEYCAP_FONT() -> f32 {
    kp(12.0)
}
pub fn KEYS_TAB_H() -> f32 {
    kp(28.0)
}
pub fn KEYS_TAB_X() -> f32 {
    kp(12.0)
}
// The keys panel's search field (iter-864's keyhelp search: 36 high, 18 in, 10 above the tabs).
pub fn KEYS_SEARCH_H() -> f32 {
    kp(36.0)
}
pub fn KEYS_SEARCH_X() -> f32 {
    kp(18.0)
}
pub fn KEYS_SEARCH_B() -> f32 {
    kp(10.0)
}
pub fn KEYS_SEARCH_GAP() -> f32 {
    kp(8.0)
}
pub fn KEYS_SEARCH_ICON() -> f32 {
    kp(16.0)
}
pub fn KEYS_CARET() -> f32 {
    kp(17.0)
}
pub fn KEYS_FOOT() -> f32 {
    kp(34.0)
}
pub fn KEYS_FOOT_GAP() -> f32 {
    kp(14.0)
}

// The windows overview (Alt-Tab), iter-864's alttab sizes at the UI scale rounded to whole px
// as its `Len::f` (32 → 26, 6 → 5, 10 → 8): row 3.5 × 26, name 4 × 26, cards at the chip
// radius, their text the caption drawn at 0.75 (11 × 0.8 × 0.75), the name in `small`.
pub fn OVERVIEW_ROW() -> f32 {
    dp(91.0)
}
pub fn OVERVIEW_NAME() -> f32 {
    dp(104.0)
}
pub fn OVERVIEW_NAME_FONT() -> f32 {
    SMALL().0
}
pub fn OVERVIEW_GAP() -> f32 {
    dp(5.0)
}
pub fn OVERVIEW_PAD() -> f32 {
    dp(8.0)
}
/// The room kept beside the sheet on each side.
pub fn OVERVIEW_MARGIN() -> f32 {
    dp(26.0)
}
/// The keys line under the rows: its gap between hints, its gap above.
pub fn OVERVIEW_KEYS_GAP() -> f32 {
    dp(10.0)
}
pub fn OVERVIEW_KEYS_TOP() -> f32 {
    dp(6.0)
}
pub fn OVERVIEW_CARD_R() -> f32 {
    dp(7.5)
}
pub fn OVERVIEW_FONT() -> f32 {
    dp(11.0)
}
/// A card's preview lines (the column's own text drawn small).
pub fn OVERVIEW_TEXT() -> f32 {
    cp(11.0) * 0.75
}
pub fn OVERVIEW_LH() -> f32 {
    OVERVIEW_TEXT() * 1.4
}
/// How many preview lines a card holds (its height less its 5 px pads).
pub fn OVERVIEW_LINES() -> usize {
    ((OVERVIEW_ROW() - 10.0) / OVERVIEW_LH()) as usize
}

// The note on a folder opened in a remote window (shell/remote_open.rs): its gap above the
// stage's foot, clear of the composer.
pub fn NOTE_BOTTOM() -> f32 {
    dp(96.0)
}

// Callouts, footnotes and framed tables in Markdown (iter-864's md tokens).
pub fn CALLOUT_PAD_X() -> f32 {
    dp(14.0)
}
pub fn CALLOUT_PAD_Y() -> f32 {
    dp(9.0)
}
pub fn FOOT_FONT() -> f32 {
    cp(13.0)
}
pub fn FOOT_LINE() -> f32 {
    cp(20.0)
}
pub fn FOOT_LABEL() -> f32 {
    cp(22.0)
}
pub fn FOOT_RULE() -> f32 {
    cp(96.0)
}
pub fn TABLE_RADIUS() -> f32 {
    cp(7.5)
}
/// Geist's average advance in ems: a table's widths before the faces load, its limits in glyphs.
pub const TABLE_GLYPH_EM: f32 = 0.56;

// Pictures in prose (notesE).
/// A note's or reply's picture is never drawn taller (iter-864's `IMAGE_MAX_H`).
pub fn PICTURE_MAX_H() -> f32 {
    dp(360.0)
}
/// A reply's pictures: iter-864's grid of thumbnails, four to the column (`image_grid`).
pub fn THUMB_GAP() -> f32 {
    cp(8.0)
}
pub const THUMB_ASPECT: f32 = 1.6;
pub fn THUMB_RADIUS() -> f32 {
    cp(15.0)
}
/// Another session's prompt (iter-864 peermsg): its head's height, its words' inset.
pub fn PEER_HEAD() -> f32 {
    cp(20.0)
}
pub fn PEER_INSET() -> f32 {
    cp(14.0)
}

// The system bar's host tabs (iter-864's topbar/sessions.rs).
pub fn HOST_TAB_H() -> f32 {
    cp(20.0)
}
pub fn HOST_TAB_PAD() -> f32 {
    cp(8.0)
}
pub fn HOST_TAB_IN() -> f32 {
    cp(5.0)
}
pub fn HOST_TAB_GAP() -> f32 {
    cp(4.0)
}
pub fn HOST_TAB_DOT() -> f32 {
    cp(6.0)
}
/// The tab's number (iter-864 NUM, whole px as its `sp`).
pub fn HOST_TAB_NUM() -> f32 {
    cp(9.5).round()
}
/// iter-864's `radius::CHIP` (7.5 at scale 1, whole px): the bars' chips, the host tabs.
pub fn CHIP_RADIUS() -> f32 {
    cp(7.5).round()
}

// The eGPU tag (iter-864's status/slots.rs; its L is a logical px: 7 L text, a 0.8 L outline).
pub fn EGPU_FS() -> f32 {
    dp(7.0)
}
pub fn EGPU_BORDER() -> f32 {
    dp(0.8)
}
/// The tag's corners (iter-864's `R_TAG`, 3 L).
pub fn EGPU_RADIUS() -> f32 {
    dp(3.0)
}

// The views chooser (iter-864 views_pop): count chips, arrangement glyphs.
pub fn VIEWS_PAD_X() -> f32 {
    dp(16.0)
}
pub fn VIEWS_PAD_Y() -> f32 {
    dp(12.0)
}
pub fn VIEWS_MIN_W() -> f32 {
    dp(320.0)
}
pub fn VIEWS_CHIP_X() -> f32 {
    dp(16.0)
}
pub fn VIEWS_CHIP_Y() -> f32 {
    dp(8.0)
}
pub fn VIEWS_CHIP_W() -> f32 {
    dp(64.0)
}
pub fn VIEWS_CHIP_R() -> f32 {
    dp(6.0)
}
pub fn VIEWS_GAP() -> f32 {
    dp(8.0)
}
pub fn VIEWS_GLYPH() -> (f32, f32) {
    (dp(48.0), dp(29.0))
}
pub fn VIEWS_GLYPH_R() -> f32 {
    dp(2.0)
}

// The unsaved file's green dot after its name in a column header (iter-864's dirty_dot).
pub fn UNSAVED_DOT() -> f32 {
    dp(6.0)
}
pub fn UNSAVED_GAP() -> f32 {
    dp(4.0)
}
/// Above and below the editor's command line, and between it and its menu.
pub fn CMD_PAD() -> f32 {
    dp(5.0)
}

// A finished turn's foot (iter-864's reply_actions): 32 buttons, CHIP corners, 14 words.
pub fn FOOT_BUTTON() -> f32 {
    cp(32.0)
}
pub fn FOOT_BUTTON_RADIUS() -> f32 {
    cp(7.5)
}
pub fn FOOT_WORDS() -> f32 {
    cp(14.0)
}

// The previous-prompts rail in the thread's left margin (iter-864's view/rail.rs).
/// A margin this wide each side at least, or the rail hides.
pub fn PROMPT_RAIL_MARGIN() -> f32 {
    cp(160.0)
}
/// Between the rail and the reading column / the pane's edge.
pub fn PROMPT_RAIL_GUTTER() -> f32 {
    cp(24.0)
}
pub fn PROMPT_RAIL_W() -> f32 {
    cp(230.0)
}
/// A prompt's row: its 13 type's line and 4 above and below.
pub fn PROMPT_RAIL_ROW() -> f32 {
    cp(28.0)
}
pub fn PROMPT_RAIL_TEXT() -> f32 {
    cp(13.0)
}
/// Where the rail starts down the pane.
pub fn PROMPT_RAIL_TOP() -> f32 {
    cp(56.0)
}
