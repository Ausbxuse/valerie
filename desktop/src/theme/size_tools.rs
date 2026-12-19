//! On-screen sizes of the feature columns and sheets (todo, terminal, picker, editor, new task and
//! inbox, windows), at the UI scale; `theme::size` re-exports them (the status bar's: size_status.rs).

#![allow(non_snake_case)]

use super::size::*;

// Todo column (todo/): iter-864's todo pane, its type at md_body / md_h2 / md_caption.
pub fn TODO_PAD_X() -> f32 {
    cp(16.0)
}
pub fn TODO_GAP() -> f32 {
    cp(12.0)
}
pub fn TODO_TICK() -> f32 {
    dp(13.0)
}
pub fn TODO_TICK_MARK() -> f32 {
    dp(10.4)
}
pub fn TODO_DEPTH() -> f32 {
    cp(16.0)
}
pub fn TODO_TITLE() -> (f32, f32) {
    (dp(15.5), dp(22.0))
}
pub fn TODO_TITLE_ABOVE() -> f32 {
    cp(12.0)
}
pub fn TODO_CAPTION() -> f32 {
    dp(11.5)
}
pub fn TODO_HEAD_TOP() -> f32 {
    dp(12.0)
}
pub fn TODO_HEAD_BELOW() -> f32 {
    dp(4.0)
}
pub fn TODO_BUTTON() -> f32 {
    cp(28.0)
}
pub fn TODO_ICON() -> f32 {
    dp(16.0)
}
pub const TODO_LIT: f32 = 0.06;

// Terminal column (term/): iter-864's shell type and padding at the UI scale 0.8.
pub const TERM_FONT: f32 = 12.0;
pub const TERM_LINE: f32 = 15.0;
pub const TERM_PAD_X: f32 = 8.0;
pub const TERM_PAD_Y: f32 = 6.0;
pub const TERM_BEAM: f32 = 2.0;
/// A hint chip's reach past its label each side, and its corners (iter-864's CHIP).
pub const TERM_HINT_PAD: f32 = 3.0;
pub fn TERM_HINT_RADIUS() -> f32 {
    cp(7.5)
}

// Picker (picker/): iter-864's picker sheet (surface.rs, picker/mod.rs) at the UI scale 0.8.
pub fn PICK_W() -> f32 {
    cp(760.0)
}
pub fn PICK_W_NAV() -> f32 {
    cp(1160.0)
}
pub const PICK_H: f32 = 0.72;
pub fn PICK_MARGIN() -> f32 {
    cp(24.0)
}
pub fn PICK_RADIUS() -> f32 {
    cp(22.5)
}
pub fn PICK_HEAD() -> f32 {
    cp(40.0)
}
pub fn PICK_ROW() -> f32 {
    cp(24.0)
}
pub fn PICK_FONT() -> f32 {
    dp(9.5)
}
pub fn PICK_UI() -> f32 {
    dp(10.5)
}
pub fn PICK_PAD() -> f32 {
    cp(8.0)
}
/// Above and below the rows: iter-864's `list_pad` (space S, 4 at the UI scale rounded: 3).
pub fn PICK_LIST_PAD() -> f32 {
    dp(3.0)
}
pub fn PICK_ROW_X() -> f32 {
    cp(16.0)
}
pub fn PICK_CHIP_RADIUS() -> f32 {
    cp(7.5)
}
pub fn PICK_TAG_H() -> f32 {
    dp(16.0)
}
pub fn PICK_ICON() -> f32 {
    dp(10.5)
}
pub const PICK_CARET: f32 = 1.5;
/// Characters of a go-to row's name column; its detail starts after it.
pub const PICK_NAME_COLS: f32 = 30.0;
/// A mono cell of `PICK_FONT`, as wide as Maple Mono's advance.
pub fn PICK_CELL() -> f32 {
    PICK_FONT() * 0.6
}
/// The navigator's columns: the groups and the agents.
pub fn NAV_GROUPS_W() -> f32 {
    cp(160.0)
}
pub fn NAV_AGENTS_W() -> f32 {
    cp(256.0)
}
/// A past session's preview (iter-864's history picker): the list's share of the sheet beside
/// it, the gap between turns, a user bubble's padding, corner and the indent it keeps.
pub const PICK_LIST_SHARE: f32 = 0.55;
pub fn PICK_CHAT_GAP() -> f32 {
    cp(12.0)
}
pub fn PICK_CHAT_BUBBLE() -> (f32, f32) {
    (cp(12.0), cp(4.0))
}
pub fn PICK_CHAT_RADIUS() -> f32 {
    cp(10.0)
}
pub fn PICK_CHAT_INDENT() -> f32 {
    cp(32.0)
}

// Editor column (editor/): iter-864's code type (13 on a 20 line, CSS) and the pane's padding.
/// To a quarter px, as iter-864's type steps: its code is 10.5 px at the default scale.
pub fn EDIT_FONT() -> f32 {
    (cp(13.0) * 4.0).round() / 4.0
}
pub fn EDIT_LINE() -> f32 {
    cp(20.0)
}
pub fn EDIT_PAD_X() -> f32 {
    cp(16.0)
}
/// The scrollbar's track at the column's right edge, which the grid ends at.
pub fn EDIT_BAR_W() -> f32 {
    dp(14.0)
}
/// Above the grid's first row: iter-864's code starts 6 px under the column's header.
pub fn EDIT_PAD_Y() -> f32 {
    cp(7.5)
}
/// Above a rendered note's first block, and a quarter of it under nvim's message sheet.
pub fn NOTE_PAD_Y() -> f32 {
    cp(24.0)
}
pub const EDIT_BEAM: f32 = 2.0;

// Sheets over the window (newtask/, inbox/): iter-864's picker sheet.
/// iter-864's list sheet (`SHEET_W_LIST` 760 at the UI scale), the pickers' width.
pub fn OVER_W() -> f32 {
    PICK_W()
}
pub fn OVER_MARGIN() -> f32 {
    dp(16.0)
}
/// Share of the window's height kept clear above and below the sheet.
pub const OVER_TOP: f32 = 0.12;
pub fn OVER_RADIUS() -> f32 {
    cp(15.0)
}
pub fn OVER_HEAD() -> f32 {
    cp(40.0)
}
pub fn OVER_ROW() -> f32 {
    cp(32.0)
}
pub const OVER_ROWS: usize = 10;
pub fn OVER_INSET() -> f32 {
    cp(8.0)
}
pub fn OVER_ROW_X() -> f32 {
    cp(16.0)
}
pub fn OVER_TAG_H() -> f32 {
    cp(20.0)
}
pub fn OVER_CHIP_RADIUS() -> f32 {
    cp(7.5)
}
pub fn OVER_FONT() -> (f32, f32) {
    (cp(14.0), cp(20.0))
}
/// The lit form field's fill: the accent at this alpha.
pub const OVER_ACCENT_SOFT: f32 = 0.14;

/// Inline code (iter-864's) in its text's size; its tint's reach beside and over its letters.
pub const INLINE_CODE: f32 = 0.875;
pub fn CODE_CHIP() -> (f32, f32) {
    (cp(4.8), cp(3.0))
}
/// What inline code adds to its row.
pub fn CODE_ROW() -> f32 {
    cp(2.0)
}
