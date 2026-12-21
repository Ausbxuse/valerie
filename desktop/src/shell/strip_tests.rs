//! Tests of `strip`: focus, moves, widths, closing, `Alt-d`, and the scroll.

use super::*;
use Action::*;

const VP: f32 = 1190.0;
const GAP: f32 = 10.0;

/// The agent column and `n` more at half the window; the last one focused.
fn strip(n: usize) -> Strip {
    let mut s = Strip::default();
    for _ in 0..n {
        s.open(0.5);
    }
    s
}

fn xs(s: &mut Strip) -> Vec<(ColId, f32, f32)> {
    s.place(VP, GAP).iter().map(|p| (p.id, p.x, p.w)).collect()
}

#[test]
fn focus_moves_and_stops_at_the_ends() {
    let mut s = strip(2);
    assert_eq!(s.focused(), 2);
    s.apply(FocusRight);
    assert_eq!(s.focused(), 2);
    for want in [1, AGENT, AGENT] {
        s.apply(FocusLeft);
        assert_eq!(s.focused(), want);
    }
}

#[test]
fn columns_move_but_the_agent_stays_first() {
    let mut s = strip(2);
    s.apply(MoveLeft);
    assert_eq!(s.ids().collect::<Vec<_>>(), [AGENT, 2, 1]);
    s.apply(MoveLeft);
    assert_eq!(s.ids().collect::<Vec<_>>(), [AGENT, 2, 1]);
    s.apply(MoveRight);
    assert_eq!(s.ids().collect::<Vec<_>>(), [AGENT, 1, 2]);
    assert_eq!(s.focused(), 2);
    s.focus(AGENT);
    s.apply(MoveRight);
    assert_eq!(s.ids().collect::<Vec<_>>(), [AGENT, 1, 2]);
}

#[test]
fn widths_step_by_tenths_and_cycle_presets() {
    let mut s = strip(1);
    let w = |s: &mut Strip| s.place(VP, GAP)[1].w;
    assert_eq!(w(&mut s), 0.5 * (VP + GAP) - GAP);
    s.apply(Wider);
    assert_eq!(w(&mut s), 0.6 * (VP + GAP) - GAP);
    for _ in 0..9 {
        s.apply(Narrower);
    }
    assert_eq!(w(&mut s), 0.1 * (VP + GAP) - GAP);
    // 0.1 → ⅓ → ½ → ⅔ → ⅓
    for share in [1.0 / 3.0, 0.5, 2.0 / 3.0, 1.0 / 3.0] {
        s.apply(WidthPreset);
        assert!((w(&mut s) - (share * (VP + GAP) - GAP)).abs() < 0.01);
    }
    s.apply(Maximise);
    assert_eq!(w(&mut s), VP);
    s.apply(Maximise);
    assert!(w(&mut s) < VP);
}

#[test]
fn the_agent_column_has_its_own_presets_and_least_width() {
    let mut s = Strip::default();
    let share = |s: &mut Strip| (s.place(VP, GAP)[0].w + GAP) / (VP + GAP);
    assert_eq!(share(&mut s), 1.0);
    for want in [2.0 / 3.0, 0.5, 1.0] {
        s.apply(WidthPreset);
        assert!((share(&mut s) - want).abs() < 0.001, "{want}");
    }
    for _ in 0..10 {
        s.apply(Narrower);
    }
    assert!((share(&mut s) - 0.3).abs() < 0.001);
}

#[test]
fn close_never_takes_the_agent_column() {
    let mut s = strip(2);
    s.apply(Close);
    assert_eq!((s.ids().count(), s.focused()), (2, 1));
    s.apply(Close);
    s.apply(Close);
    assert_eq!(s.ids().collect::<Vec<_>>(), [AGENT]);
    // the agent left alone takes the whole window again
    assert_eq!(xs(&mut s), [(AGENT, 0.0, VP)]);
    // closing another column keeps the focus where it is
    let mut s = strip(3);
    s.focus(2);
    s.close(1);
    s.close(AGENT);
    assert_eq!(
        (s.ids().collect::<Vec<_>>(), s.focused()),
        (vec![AGENT, 2, 3], 2)
    );
    s.close(3);
    assert_eq!(s.focused(), 2);
}

#[test]
fn alt_d_goes_to_the_agent_and_back_to_the_column_used_last() {
    let mut s = strip(3);
    s.apply(FocusLeft);
    assert_eq!(s.focused(), 2);
    s.apply(ToggleAgent);
    assert_eq!(s.focused(), AGENT);
    s.apply(ToggleAgent);
    assert_eq!(s.focused(), 2);
    // with no column used yet, the first one right of the agent
    let mut s = Strip::default();
    s.apply(ToggleAgent);
    assert_eq!(s.focused(), AGENT);
    s.open(0.5);
    s.focus(AGENT);
    s.back = None;
    s.apply(ToggleAgent);
    assert_eq!(s.focused(), 1);
}

#[test]
fn prefix_semicolon_goes_to_the_column_focused_before() {
    let mut s = strip(3);
    s.apply(FocusPrevious);
    assert_eq!(s.focused(), 2);
    s.apply(FocusPrevious);
    assert_eq!(s.focused(), 3);
    s.focus(AGENT);
    s.apply(FocusPrevious);
    assert_eq!(s.focused(), 3);
    s.apply(FocusPrevious);
    assert_eq!(s.focused(), AGENT, "the agent's column too");
    // a closed column is no longer there to go back to
    s.focus(2);
    s.close(AGENT + 1);
    s.focus(AGENT);
    s.close(2);
    s.apply(FocusPrevious);
    assert_eq!(s.focused(), AGENT);
}

#[test]
fn the_strip_scrolls_just_enough_to_show_the_focus() {
    let mut s = strip(3);
    let half = 0.5 * (VP + GAP) - GAP;
    // the focus is the last column: it ends at the viewport's right edge
    let placed = xs(&mut s);
    let last = placed[3];
    assert_eq!(last.1 + last.2, VP);
    // one to the left is still in view: nothing moves
    s.apply(FocusLeft);
    assert_eq!(xs(&mut s), placed);
    // the next one is off the left edge: it comes in flush left
    s.apply(FocusLeft);
    let placed = xs(&mut s);
    assert_eq!((placed[1].0, placed[1].1), (1, 0.0));
    assert_eq!(placed[2].1, half + GAP);
    // The agent and its first neighbour fit together.
    s.apply(FocusLeft);
    assert_eq!(xs(&mut s)[0], (AGENT, 0.0, half));
}

#[test]
fn a_short_strip_never_scrolls() {
    let mut s = strip(1);
    s.apply(FocusLeft);
    s.apply(Narrower);
    s.focus(1);
    assert_eq!(xs(&mut s)[0].1, 0.0);
}

#[test]
fn a_column_opened_from_the_whole_window_agent_makes_room() {
    let third = 1.0 / 3.0;
    // (agent's share before, opened from the agent, agent's share after)
    for (before, from_agent, after) in [
        (1.0, true, 0.5),
        (0.5, true, 0.5),
        (1.0, false, 1.0),
        (third, true, third),
    ] {
        let mut s = strip(usize::from(!from_agent));
        s.focus(AGENT);
        s.cols[0].share = before;
        if !from_agent {
            s.focus(1);
        }
        s.open(0.5);
        assert_eq!(s.cols[0].share, after, "{before} {from_agent}");
    }
    let mut s = Strip::default();
    s.apply(Maximise);
    s.open(0.5);
    assert!(!s.cols[0].max);
    assert_eq!(xs(&mut s)[0].1, 0.0);
}

#[test]
fn a_bare_window_has_no_agent_column() {
    let mut s = Strip::bare();
    assert!(s.is_empty());
    assert_eq!(xs(&mut s), vec![], "an empty window places nothing");
    s.apply(FocusLeft);
    let shell = s.open(0.5);
    assert_eq!(
        (s.focused(), s.widths()),
        (shell, vec![(shell, 0.5, false)])
    );
    s.close(shell);
    assert_eq!(s.focused(), shell, "its last column stays");
    let next = s.open(0.5);
    s.apply(MoveLeft);
    assert_eq!(
        s.ids().collect::<Vec<_>>(),
        vec![next, shell],
        "any column may go first"
    );
    s.apply(ToggleAgent);
    assert_eq!(s.focused(), next, "no agent column to go to");
    s.close(next);
    assert_eq!(
        (s.focused(), s.widths()),
        (shell, vec![(shell, 1.0, false)])
    );
    s.apply(Narrower);
    assert_eq!(s.widths()[0].1, 0.9, "no agent minimum");
}

/// A bare window's lone column the window wide (its first shell) gives half to a second column,
/// so both are in view (the first scrolled half off the stage and faded out).
#[test]
fn a_second_column_beside_a_bare_window_s_lone_one_keeps_both_in_view() {
    let mut s = Strip::bare();
    let shell = s.open(1.0);
    let next = s.open(0.5);
    let placed = s.place(VP, GAP);
    for p in &placed {
        assert!(p.x >= 0.0 && p.x + p.w <= VP + 0.5, "{p:?} in view");
    }
    assert_eq!(s.widths(), vec![(shell, 0.5, false), (next, 0.5, false)]);
}

#[test]
fn new_and_restored_agent_browser_pairs_fit_with_either_focus() {
    for restore in [false, true] {
        let mut s = Strip::default();
        let browser = s.open(0.5);
        if restore {
            s.set_widths(&[(2.0 / 3.0, false), (0.5, false)], 0);
        }
        for id in [AGENT, browser, AGENT] {
            s.focus(id);
            for (vp, gap) in [(VP, GAP), (3712.0, 20.0)] {
                let placed = s.place(vp, gap);
                assert_eq!(s.views.shown, 2);
                assert_eq!(placed[0].x, 0.0);
                assert_eq!(placed[0].w + gap, placed[1].x);
                assert_eq!(placed[1].x + placed[1].w, vp);
            }
        }
    }
}

#[test]
fn a_third_wide_neighbour_and_custom_saved_widths_still_fit() {
    let mut s = Strip::default();
    s.open(1.0 / 3.0);
    assert!((s.widths()[0].1 - 2.0 / 3.0).abs() < 0.001);
    s.set_widths(&[(0.6, false), (0.4, false)], 0);
    assert_eq!(s.widths()[0].1, 0.6);
    assert_eq!(s.widths()[1].1, 0.4);
}
