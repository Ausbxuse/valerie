//! On-screen sizes of the status bar (status/): its rings, the agents' marks and the tooltip cards,
//! at the UI scale; `theme::size` re-exports them.

#![allow(non_snake_case)]

use super::size::*;

/// The clock's text (every big figure; whole px, iter-864's `sp(11)`); the modules' two-line
/// text, its rows and their gap.
pub fn ST_FS() -> f32 {
    cp(11.0).round()
}
pub fn ST_MOD_FS() -> f32 {
    dp(7.5)
}
pub fn ST_ROW_H() -> f32 {
    dp(7.5)
}
pub fn ST_LINE_GAP() -> f32 {
    dp(1.0)
}
/// Between the corner's items; between a module's meter and its column; arrow to rate.
pub fn ST_GROUP_GAP() -> f32 {
    dp(14.0)
}
pub fn ST_INNER() -> f32 {
    dp(5.0)
}
pub fn ST_ARROW_GAP() -> f32 {
    dp(4.0)
}
/// One figure of the modules' mono face (a slot is a count of these).
pub fn ST_FIG() -> f32 {
    ST_MOD_FS() * 0.6
}
/// The rings' box; the outer (week) ring and the inner (5-hour, context) one.
pub fn RING_D() -> f32 {
    dp(16.0)
}
pub fn RING_OUT_R() -> f32 {
    dp(7.4)
}
pub fn RING_OUT_W() -> f32 {
    dp(1.0)
}
pub fn RING_R() -> f32 {
    dp(5.6)
}
pub fn RING_W() -> f32 {
    dp(1.6)
}
/// The CPU graph, as tall as a module's two lines; the loads it keeps.
pub fn GRAPH_W() -> f32 {
    dp(28.0)
}
pub fn GRAPH_H() -> f32 {
    dp(16.0)
}
pub const SPARK_N: usize = 24;
/// The agents' marks, the room around and between them, the working mark's extra room before
/// its count, and the count to its subagents' "(2)".
pub fn ST_MARK() -> f32 {
    cp(12.0)
}
pub fn ST_MARK_GAP() -> f32 {
    cp(3.0)
}
pub fn ST_WORK_PAD() -> f32 {
    cp(2.0)
}
pub fn ST_SUBS_GAP() -> f32 {
    (ST_FS() * 0.3).round()
}
/// The battery lying: body, nub, box.
pub fn BAT_W() -> f32 {
    dp(20.0)
}
pub fn BAT_H() -> f32 {
    dp(11.0)
}
pub fn BAT_NUB_W() -> f32 {
    dp(1.5)
}
pub fn BAT_NUB_H() -> f32 {
    dp(5.0)
}
/// The tooltip card (iter-864's, in whole px): its side and top padding, corner, type and line,
/// the process rows' smaller type, its least width, the gap between its columns, between its
/// sections and between its rows, the graph's height and the meters' thickness.
pub fn CARD_PAD() -> (f32, f32) {
    (cp(12.0).round(), cp(10.0).round())
}
pub fn CARD_RADIUS() -> f32 {
    cp(8.0).round()
}
pub fn CARD_TEXT() -> (f32, f32) {
    (cp(12.0).round(), cp(17.0).round())
}
pub fn CARD_SMALL() -> f32 {
    cp(11.5).round()
}
pub fn CARD_W() -> f32 {
    cp(210.0).round()
}
pub fn CARD_GAP() -> f32 {
    cp(16.0).round()
}
pub fn CARD_SECTION() -> f32 {
    cp(8.0).round()
}
pub fn CARD_ROW_GAP() -> f32 {
    cp(3.0).round()
}
pub fn CARD_GRAPH_H() -> f32 {
    cp(34.0).round()
}
pub fn CARD_METER() -> f32 {
    cp(4.0).round()
}
/// The agent header's subagents meter (iter-864's subB, its bbar sizes): the ring, its stroke
/// (0.16 of it, at least 1.2), the gap between its parts, the busiest task's widest.
pub fn SUBS_RING() -> f32 {
    dp(10.0)
}
pub fn SUBS_RING_W() -> f32 {
    (SUBS_RING() * 0.16).max(1.2)
}
pub fn SUBS_GAP() -> f32 {
    dp(4.0)
}
pub fn SUBS_TASK_W() -> f32 {
    dp(160.0)
}
/// Context from this percent on takes the need colour.
pub const CTX_HOT: u32 = 80;
