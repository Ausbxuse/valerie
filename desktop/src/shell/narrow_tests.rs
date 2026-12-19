//! The system bar at the user's window widths (2560 to 600 px at scale 2): the host tabs, the
//! minimap's pill and the status corner as boxes, which never overlap and stay on the bar.

use super::host_tabs::tabs_w;
use super::minimap::{Block, least, pill_w, place, row_w};
use crate::status::fit::{
    CLEAR, Compact, FitIn, Wid, corner_w, fit_compact, fit_corner, wants_demo,
};
use crate::theme::size;

/// The demo's three hosts' (number, name) widths: Geist Medium at the bar's text, about 0.58 em.
fn hosts() -> Vec<(f32, f32)> {
    let em = |n: usize, fs: f32| n as f32 * 0.58 * fs;
    ["desk", "hub1", "gpu-001"]
        .iter()
        .map(|n| (em(1, size::HOST_TAB_NUM()), em(n.len(), size::BAR_TEXT())))
        .collect()
}

/// Five columns' blocks at full width (the agent, two terminals, a note, the todo).
fn row() -> Vec<Block> {
    let mut x = 0.0;
    [17.0, 11.0, 11.0, 17.0, 11.5]
        .iter()
        .enumerate()
        .map(|(i, &w)| {
            let b = Block {
                id: i as u64,
                x,
                w,
                focused: i == 0,
                shown: true,
            };
            x += w + 1.5;
            b
        })
        .collect()
}

/// What the bar shows `bar_w` wide: the compaction, the corner's modules, the boxes (left,
/// right) of the tabs, the pill (none: no room) and the corner.
type Boxes = (Compact, Vec<Wid>, [f32; 2], Option<[f32; 2]>, [f32; 2]);

fn lay_out(bar_w: f32) -> Boxes {
    let wants = wants_demo();
    let name_w = 7.0 * 0.58 * size::BAR_TEXT(); // "valerie"
    let mut blocks = row();
    let fit = FitIn {
        bar_w,
        tabs_full: tabs_w(&hosts(), true),
        tabs_short: tabs_w(&hosts(), false),
        pill_min: pill_w(name_w, least(blocks.len())),
    };
    let c = fit_compact(fit, &wants);
    let vis = fit_corner(&wants, fit.budget(c));
    let side = size::BAR_SIDE();
    let tabs = tabs_w(&hosts(), c.tab_names);
    let corner = corner_w(&wants, &vis);
    let pill = place(bar_w, (tabs, corner), name_w, &mut blocks).map(|(x, cut)| {
        let w = pill_w(name_w, row_w(&blocks));
        [x, x + cut.map_or(w, |most| w.min(most))]
    });
    let corner_box = [bar_w - side - corner, bar_w - side];
    (c, vis, [side, side + tabs], pill, corner_box)
}

#[test]
fn nothing_overlaps_at_any_width() {
    for px in [2560.0, 1700.0, 1279.0, 1000.0, 800.0, 600.0] {
        let bar_w: f32 = px / 2.0;
        let (c, vis, tabs, pill, corner) = lay_out(bar_w);
        eprintln!("{px} px: {c:?} {vis:?} tabs {tabs:?} pill {pill:?} corner {corner:?}");
        assert!(tabs[1] <= corner[0], "{px}: the tabs run into the corner");
        assert!(
            corner[0] >= 0.0 && corner[1] <= bar_w,
            "{px}: the corner leaves the bar"
        );
        assert!(vis.contains(&Wid::Time), "{px}: the clock stays");
        let Some(pill) = pill else { continue };
        assert!(
            pill[0] >= tabs[1] + CLEAR - 0.5,
            "{px}: the pill over the tabs"
        );
        assert!(
            pill[1] <= corner[0] - CLEAR + 0.5,
            "{px}: the pill over the corner"
        );
    }
}

#[test]
fn wide_shows_everything_and_half_width_keeps_the_pill_whole() {
    let (c, vis, ..) = lay_out(1280.0);
    assert_eq!(c, Compact::FULL);
    assert_eq!(
        vis.len(),
        wants_demo().len(),
        "the user's full width: the whole corner"
    );
    // the user's half width (1279 px at scale 2): the name and every block, no cut
    let (_, _, _, pill, _) = lay_out(639.5);
    let [x0, x1] = pill.expect("a pill at half width");
    let whole = pill_w(7.0 * 0.58 * size::BAR_TEXT(), least(row().len()));
    assert!(
        x1 - x0 >= whole - 0.5,
        "the pill whole: {} < {whole}",
        x1 - x0
    );
}
