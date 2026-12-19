//! Both palettes against WCAG contrast: every text, icon and mark colour on the grounds it is really drawn on, the wallpaper under the glass included.

use super::*;
use crate::glass::{Mode, ROOT_ALPHA, root_over};
use crate::theme::decor::Pal;
use crate::theme::{TERM_DARK, TERM_LIGHT, size};

/// Body text's floor.
const BODY: f32 = 7.0;

type Ground = (&'static str, Hsla);

/// Light's colours are the original theme's, unchanged; these of them fall short of the floors.
/// Each with the least contrast it has on any ground it is checked on: none may get fainter, and
/// no other may join them.
const SHORT: &[(&str, f32)] = &[
    ("ansi", 3.52),
    ("blue", 3.96),
    ("del", 3.40),
    ("done", 3.46),
    ("empty send", 2.10),
    ("fail", 3.81),
    ("function", 3.83),
    ("green", 3.57),
    ("hint", 3.37),
    ("hot", 3.28),
    ("idle", 4.05),
    ("insert", 3.46),
    ("mild", 2.91),
    ("need", 2.97),
    ("prompt", 2.46),
    ("purple", 4.04),
    ("quiet header", 2.50),
    ("rail tool", 2.81),
    ("red", 3.54),
    ("setting", 2.65),
    ("string", 2.85),
    ("term", 3.45),
    ("text-3", 2.37),
    ("thought", 2.37),
    ("type", 3.28),
    ("visual", 3.43),
    ("warm", 2.09),
    ("warning", 4.19),
    ("work", 3.74),
    ("yellow", 3.41),
];

/// What `ink` must hold: `min`, or in light what the original gives it.
fn floor(t: &Theme, ink: &str, min: f32) -> f32 {
    let short = SHORT.iter().find(|s| !t.dark && s.0 == ink);
    short.map_or(min, |s| s.1.min(min))
}

/// Every pair of `inks` and `grounds` under `min`, as "theme: ink on ground 3.21".
fn faint(t: &Theme, min: f32, inks: &[Ground], grounds: &[Ground]) -> Vec<String> {
    let kind = if t.dark { "dark" } else { "light" };
    let pairs = inks
        .iter()
        .flat_map(|i| grounds.iter().map(move |g| (i, g)));
    pairs
        .filter(|(i, g)| ratio(i.1, g.1) < floor(t, i.0, min))
        .map(|(i, g)| format!("{kind}: {} on {} {:.2} < {min}", i.0, g.0, ratio(i.1, g.1)))
        .collect()
}

/// The grounds words are drawn on.
fn grounds(t: &Theme) -> Vec<Ground> {
    let on = |top: Hsla, under: Hsla| over(top, under);
    vec![
        ("page", t.page),
        ("backdrop", t.backdrop),
        ("bar", t.bar_frame),
        ("code", t.code_bg),
        ("code span", t.code_span),
        ("composer", t.composer),
        ("settings", t.set_sheet),
        ("settings page", t.set_pane),
        ("picker", on(t.pick_sheet, t.page)),
        ("float", Pal::of(t).card),
        ("capsule", on(t.capsule, t.page)),
        ("tile", on(t.bar_fg.opacity(size::TILE_FILL), t.backdrop)),
    ]
}

/// The grounds of a row or tile under the pointer, chosen or current.
fn lit(t: &Theme) -> Vec<Ground> {
    let tile = t.bar_fg.opacity(size::TILE_FILL_HOVER);
    vec![
        ("picked row", over(t.pick_sel, over(t.pick_sheet, t.page))),
        ("hovered row", over(t.hover, t.page)),
        ("navigator's row", over(t.text.opacity(0.11), t.page)),
        ("hovered tile", over(tile, t.backdrop)),
        ("added line", over(t.diff_add, t.code_bg)),
        ("deleted line", over(t.diff_del, t.code_bg)),
    ]
}

fn states(t: &Theme) -> Vec<Ground> {
    vec![
        ("green", t.green),
        ("blue", t.blue),
        ("purple", t.purple),
        ("yellow", t.yellow),
        ("red", t.red),
        ("work", t.mark_work),
        ("need", t.mark_need),
        ("fail", t.mark_fail),
        ("done", t.mark_done),
        ("insert", t.status().insert),
        ("visual", t.status().visual),
        ("term", t.status().term),
        ("hint", t.status().hint),
        ("prompt", t.status().prompt),
        ("del", t.status().del),
        ("hot", t.status().crit),
        ("mild", t.status().ok),
        ("warm", t.status().warn),
        ("setting", t.status().setting),
    ]
}

fn assert_none(bad: Vec<String>) {
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn ratios_as_wcag() {
    let r = |a, b| ratio(hex(a, 1.0), hex(b, 1.0));
    assert!((r(0xffffff, 0x000000) - 21.0).abs() < 0.01);
    assert!((r(0x767676, 0xffffff) - 4.54).abs() < 0.01);
    assert_eq!(bits(over(hex(0x000000, 0.5), hex(0xffffff, 1.0))), 0x808080);
}

#[test]
fn body_text() {
    for t in [Theme::dark(), Theme::light()] {
        let inks = [("text", t.text), ("bar text", t.bar_fg)];
        let all = [grounds(&t), lit(&t)].concat();
        assert_none(faint(&t, BODY, &inks, &all));
        let pairs = [
            (("bubble's text", t.bubble_fg), ("bubble", t.bubble)),
            (("shown tile", t.bar_frame), ("its fill", t.bar_fg)),
            (("send arrow", t.send_fg), ("its disc", t.send_bg)),
        ];
        for (ink, ground) in pairs {
            assert_none(faint(&t, BODY, &[ink], &[ground]));
        }
    }
}

/// Text-2 and text-3 are words to read (captions, hints, steps): 4.5:1. Dark keeps the look the
/// user has, short of that: its text-3 everywhere, and its text-2 in a bubble or on a lit row,
/// hold 3:1. A bubble's only words are its own.
#[test]
fn secondary_text() {
    for t in [Theme::dark(), Theme::light()] {
        let two = [
            ("text-2", t.text_2),
            ("bar muted", t.bar_muted),
            ("idle", t.mark_idle),
        ];
        let three = [("text-3", t.text_3), ("thought", t.thought)];
        let (plain, lit) = (grounds(&t), lit(&t));
        if t.dark {
            let (spans, rest): (Vec<_>, _) =
                plain.iter().copied().partition(|g| g.1 == t.code_span);
            assert_none(faint(&t, TEXT, &two, &rest));
            assert_none(faint(&t, ICON, &two, &[spans, lit].concat()));
            assert_none(faint(&t, ICON, &three, &rest));
        } else {
            let all = [plain, lit].concat();
            assert_none(faint(&t, TEXT, &two, &all));
            assert_none(faint(&t, TEXT, &three, &all));
        }
    }
}

/// The state and status colours are words (counts, modes, links) and marks; on their own tint in
/// a header's capsule, a picker's tag and chips.
#[test]
fn state_colours() {
    for t in [Theme::dark(), Theme::light()] {
        let mut bad = faint(&t, TEXT, &states(&t), &[grounds(&t), lit(&t)].concat());
        let (off, on) = t.pick_chip;
        for ink in states(&t) {
            for a in [t.capsule_tint, 0.16, off, on] {
                let ground = ("its own tint", over(ink.1.opacity(a), t.page));
                bad.extend(faint(&t, TEXT, &[ink], &[ground]));
            }
        }
        assert_none(bad);
    }
}

/// Faded things still show: an unfocused column's header, the send button of an empty composer.
#[test]
fn faded() {
    for t in [Theme::dark(), Theme::light()] {
        let quiet = [("quiet header", t.bar_muted.opacity(t.quiet))];
        assert_none(faint(&t, ICON, &quiet, &[("page", t.page)]));
        let disc = over(t.send_bg.opacity(t.send_empty), t.composer);
        let arrow = over(t.send_fg.opacity(t.send_empty), t.composer);
        assert_none(faint(&t, ICON, &[("empty send", arrow)], &[("disc", disc)]));
    }
}

/// The editor's own marks on its page: the line numbers, git's bars, the diagnostics' words.
#[test]
fn editor_marks() {
    for t in [Theme::dark(), Theme::light()] {
        let p = Pal::of(&t);
        let marks = [
            ("number", p.num),
            ("added", p.add),
            ("changed", p.change),
            ("deleted", p.del),
        ];
        assert_none(faint(&t, ICON, &marks, &[("page", t.page)]));
        let words = [
            ("error", p.err),
            ("warning", p.warn),
            ("this number", p.num_cur),
        ];
        assert_none(faint(
            &t,
            TEXT,
            &words,
            &[("page", t.page), ("card", p.card)],
        ));
    }
}

/// The rail's and bars' words over the wallpaper. Light's backdrop is solid, so none shows
/// through; dark's glass is the user's, over a dark wallpaper as theirs.
#[test]
fn over_the_wallpaper() {
    let backdrop = |t: &Theme, wall| {
        let glass = root_over(Mode::Compositor, ROOT_ALPHA, t.backdrop, t.dark);
        over(glass, hex(wall, 1.0))
    };
    let t = Theme::light();
    for wall in [0xffffff, 0xbcbcbc, 0x4c4c4c, 0x000000] {
        let ground = [("glass", backdrop(&t, wall))];
        let inks = [("bar muted", t.bar_muted), ("rail tool", t.text_3)];
        assert_none(faint(&t, TEXT, &inks, &ground));
        assert_none(faint(&t, TEXT, &states(&t), &ground));
    }
    let t = Theme::dark();
    let ground = [("glass", backdrop(&t, 0x303030))];
    assert_none(faint(&t, TEXT, &[("bar muted", t.bar_muted)], &ground));
    assert_none(faint(&t, ICON, &[("rail tool", t.text_3)], &ground));
}

/// The syntax colours the app draws, and the terminal's on its page.
#[test]
fn code_and_terminal() {
    for (t, c) in [(Theme::light(), &TERM_LIGHT), (Theme::dark(), &TERM_DARK)] {
        let s = t.syntax();
        let inks = [
            ("keyword", s.keyword),
            ("function", s.function),
            ("string", s.string),
            ("syntax number", s.number),
            ("type", s.ty),
        ];
        let card = [("float", Pal::of(&t).card)];
        assert_none(faint(&t, TEXT, &inks, &card));
        let page = [("page", t.page)];
        assert_none(faint(&t, TEXT, &[("dim", t.text.opacity(c.dim))], &page));
        if !t.dark {
            let ansi: Vec<Ground> = c.ansi.iter().map(|a| ("ansi", hex(*a, 1.0))).collect();
            assert_none(faint(&t, TEXT, &ansi, &page));
        }
    }
}
