//! status/fit.rs's tests: the compaction order, the drop order, the modules' widths.

use super::*;

/// The demo's corner: three working agents (five subagents), one asking, one finished; the CPU,
/// the network, the context, the usage, the battery, the clock.
pub(crate) fn demo() -> Vec<Want> {
    let c = Counts {
        work: 3,
        asks: 1,
        done: 1,
        subs: 5,
    };
    let w = |wid, w| Want {
        wid,
        w,
        keep: false,
    };
    vec![
        w(Wid::Agents, agents_w(&c)),
        w(Wid::Cpu, cpu_w()),
        w(Wid::Net, net_w()),
        w(Wid::Ctx, ctx_w()),
        w(Wid::Usage, usage_w()),
        w(Wid::Bat, bat_w()),
        Want {
            wid: Wid::Time,
            w: clock_w(),
            keep: true,
        },
    ]
}

/// iter-864's test: the bar compacts in order (the battery's watts, then the host names), then
/// drops modules; the clock always stays; wide, nothing is given up.
#[test]
fn the_bar_compacts_by_priority_and_never_overlaps() {
    let wants = demo();
    let fit = |bar_w: f32| FitIn {
        bar_w,
        tabs_full: 190.0,
        tabs_short: 75.0,
        pill_min: 110.0,
    };
    assert_eq!(fit_compact(fit(1280.0), &wants), Compact::FULL);
    let mut last = 0;
    for w in [
        1280.0, 1000.0, 850.0, 700.0, 639.5, 560.0, 500.0, 400.0, 300.0,
    ] {
        let c = fit_compact(fit(w), &wants);
        let rank = LEVELS.iter().position(|l| *l == c).unwrap();
        assert!(
            rank >= last,
            "{w}: levels never come back as the bar narrows"
        );
        last = rank;
        let budget = fit(w).budget(c);
        let vis = fit_corner(&wants, budget);
        assert!(vis.contains(&Wid::Time), "{w}: the clock never goes");
        if budget >= clock_w() {
            let cw = corner_w(&wants, &vis);
            assert!(
                cw <= budget + 0.5,
                "{w}: the corner overlaps ({cw} > {budget})"
            );
        }
    }
    assert_eq!(
        LEVELS[1],
        Compact {
            bat_detail: true,
            tab_names: false
        },
        "the tabs' names go before the battery's watts"
    );
    assert_eq!(
        LEVELS[2],
        Compact {
            bat_detail: false,
            tab_names: false
        }
    );
}

/// The corner drops in iter-864's order, keeping what must stay.
#[test]
fn a_narrow_corner_drops_in_order_and_keeps_what_must_stay() {
    let mut wants = demo();
    let all: Vec<Wid> = wants.iter().map(|w| w.wid).collect();
    let full = corner_w(&wants, &all);
    assert_eq!(fit_corner(&wants, full), all, "room for all: all");
    let vis = fit_corner(&wants, full - 1.0);
    assert!(
        !vis.contains(&Wid::Net) && vis.contains(&Wid::Cpu),
        "{vis:?}"
    );
    let gone = |vis: &[Wid]| all.iter().filter(|w| !vis.contains(w)).count();
    let mut dropped = 0;
    for budget in (0..full as usize).rev().step_by(10) {
        let vis = fit_corner(&wants, budget as f32);
        assert!(gone(&vis) >= dropped, "{budget}: a module came back");
        dropped = gone(&vis);
    }
    assert_eq!(fit_corner(&wants, 1.0), [Wid::Time], "the clock alone");
    // the battery low and the usage at 80 % stay
    for w in wants
        .iter_mut()
        .filter(|w| matches!(w.wid, Wid::Bat | Wid::Usage))
    {
        w.keep = true;
    }
    assert_eq!(fit_corner(&wants, 1.0), [Wid::Usage, Wid::Bat, Wid::Time]);
}

/// The agents' module is as wide as its groups and counts.
#[test]
fn the_agents_width_follows_its_groups() {
    let one = Counts {
        work: 1,
        ..Default::default()
    };
    let gap = size::ST_MARK_GAP();
    let digit = size::ST_FS() * 0.6;
    let w1 = 2.0 * gap + size::ST_MARK() + size::ST_WORK_PAD() + digit + gap;
    assert!((agents_w(&one) - w1).abs() < 1e-3);
    let ten = Counts { work: 10, ..one };
    assert!((agents_w(&ten) - agents_w(&one) - digit).abs() < 1e-3);
    let subs = Counts { subs: 5, ..one };
    assert!(agents_w(&subs) > agents_w(&one));
    assert!(Counts::default().groups().is_empty());
    let only_subs = Counts {
        subs: 2,
        ..Default::default()
    };
    assert_eq!(only_subs.groups(), [("work", 0)]);
}
