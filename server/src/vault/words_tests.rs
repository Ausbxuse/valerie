//! Tests of `words`: a Home.md line's kind, words, box and dates, read as the phone reads them.

use valerie_proto::vault::LineKind;

use super::words::*;

#[test]
fn kinds() {
    let cases = [
        ("- [ ] Tea", LineKind::Todo),
        ("  * [x] Tea", LineKind::Todo),
        ("- [ ]", LineKind::Todo),
        ("- a thought", LineKind::Note),
        ("## Todo", LineKind::Heading),
        ("#tag only", LineKind::Text),
        ("   ", LineKind::Blank),
        ("plain words", LineKind::Text),
    ];
    for (raw, want) in cases {
        assert_eq!(kind(raw), want, "{raw:?}");
    }
}

/// The words are edited in place on the phone; the mark, box, dates and repeat stay.
#[test]
fn a_reword_keeps_dates_repeats_and_spaces() {
    let cases = [
        (
            "- [ ] Tea ➕ 2026-12-01",
            "Coffee",
            "- [ ] Coffee ➕ 2026-12-01",
        ),
        (
            "- [ ] Tea ⏰ 2026-12-12 9:00 🔁 every day",
            "Coffee",
            "- [ ] Coffee ⏰ 2026-12-12 9:00 🔁 every day",
        ),
        (
            "- [ ] Tea 🔁 every week ➕ 2026-12-01",
            "Green tea",
            "- [ ] Green tea 🔁 every week ➕ 2026-12-01",
        ),
        ("  * [x] Tea  ", "Coffee", "  * [x] Coffee  "),
        (
            "- [ ] Tea  time 📅 2026-12-20",
            "Tea at five",
            "- [ ] Tea at five 📅 2026-12-20",
        ),
        ("+ [ ] Tea", "Coffee", "+ [ ] Coffee"),
        (
            "- a thought ➕ 2026-12-01 ",
            "a better one",
            "- a better one ➕ 2026-12-01 ",
        ),
        ("1. first", "one", "1. one"),
    ];
    for (raw, new, want) in cases {
        assert_eq!(
            reword(raw, new).as_deref(),
            Some(want),
            "{raw:?} -> {new:?}"
        );
        assert_eq!(key(want), new, "the words are the key");
    }
    assert_eq!(reword("## Todo", "x"), None, "a heading is no list item");
}

#[test]
fn ticking_drops_the_done_date() {
    let cases = [
        ("- [ ] Tea ➕ 2026-12-01", true, "- [x] Tea ➕ 2026-12-01"),
        (
            "- [x] Tea ✅ 2026-12-02 ➕ 2026-12-01",
            false,
            "- [ ] Tea ➕ 2026-12-01",
        ),
        ("- [X] Tea", false, "- [ ] Tea"),
        ("\t- [ ] deep [x] box", true, "\t- [x] deep [x] box"),
    ];
    for (raw, done, want) in cases {
        assert_eq!(set_done(raw, done), want, "{raw:?}");
    }
}

#[test]
fn depth_and_done_date_as_the_phone_reads_them() {
    assert_eq!(depth("\t\t- [ ] x"), 2);
    assert_eq!(depth("        - [ ] x"), 2);
    assert_eq!(depth("  - [ ] x"), 0);
    assert_eq!(done_date("- [x] Tea ✅ 2026-12-12"), Some("2026-12-12"));
    assert_eq!(done_date("- [x] Tea ✅ 2026-13-45"), None);
    assert_eq!(heading("### Later "), Some((3, "Later")));
    assert_eq!(task("- [x] Tea"), Some(true));
    assert_eq!(task("- [-] Tea"), None);
}
