//! Each corner module's width from its fixed slots and sizes (status/bar.rs draws them; every
//! value sits in a slot as wide as its widest form, so a module is as wide whatever it reads).

use super::Counts;
use crate::theme::size;

/// One figure of the modules' two-line text; of the big text (the clock, the agents' counts).
fn fig(n: usize) -> f32 {
    n as f32 * size::ST_FIG()
}
fn big(n: usize) -> f32 {
    n as f32 * size::ST_FS() * 0.6
}

/// A meter (graph, ring, battery) and its two-line column `n` figures wide.
fn metered(meter: f32, n: usize) -> f32 {
    meter + size::ST_INNER() + fig(n)
}

/// The agents' marks, each with its count (the working one's subagents "(2)" after it).
pub fn agents_w(c: &Counts) -> f32 {
    let gap = size::ST_MARK_GAP();
    let mut kids = 0;
    let mut w = 2.0 * gap;
    for (key, n) in c.groups() {
        w += size::ST_MARK() + big(n.to_string().len());
        kids += 2;
        if key == "work" {
            w += size::ST_WORK_PAD();
            if c.subs > 0 {
                w += big(format!("({})", c.subs).len()) + size::ST_SUBS_GAP() - gap;
                kids += 1;
            }
        }
    }
    w + (kids as f32 - 1.0).max(0.0) * gap
}

/// The eGPU tag: "GPU" in a 1 px outline.
pub fn gpu_w() -> f32 {
    let fs = size::EGPU_FS();
    3.0 * 0.6 * fs + 0.15 * fs + 2.0 * 3.0 + 2.0 * size::EGPU_BORDER()
}

/// The CPU graph, then the temperature over the memory ("99°" / "32G").
pub fn cpu_w() -> f32 {
    metered(size::GRAPH_W(), 4)
}

/// An arrow and a rate with its "/s", up over down.
pub fn net_w() -> f32 {
    fig(1) + size::ST_ARROW_GAP() + fig(4) + fig(2)
}

/// The context ring, then the percent over the tokens ("100%" / "1.0M").
pub fn ctx_w() -> f32 {
    metered(size::RING_D(), 5)
}

/// The usage ring, then the percent over the reset ("100%" / "9h59").
pub fn usage_w() -> f32 {
    metered(size::RING_D(), 4)
}

/// The battery lying, then the percent over the watts; as wide without the watts (their slot
/// stays, as iter-864's).
pub fn bat_w() -> f32 {
    metered(size::BAT_W() + 0.5 + size::BAT_NUB_W(), 4)
}

/// The clock: the weekday, then HH:MM.
pub fn clock_w() -> f32 {
    big(3) + size::cp(5.0) + big(5)
}
