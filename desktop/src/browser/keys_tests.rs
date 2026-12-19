//! Tests of the vimium keys: single keys, prefixes and counts, what goes to the page, the
//! address one level up, zoom steps.

use super::*;

fn run(keys: &[&str]) -> Vec<Vim> {
    let mut v = VimKeys::default();
    keys.iter().map(|k| v.feed(Some(k), false)).collect()
}

#[test]
fn single_keys() {
    use Vim::*;
    let got = run(&["j", "k", "h", "l", "d", "u", "G", "H", "L", "r", "o", "f"]);
    let want = [
        Lines(1),
        Lines(-1),
        Columns(-1),
        Columns(1),
        Half(1),
        Half(-1),
        Bottom,
        Back,
        Forward,
        Reload,
        Open { new: false },
        Hints { new: false },
    ];
    assert_eq!(got, want);
    let got = run(&["O", "F", "/", "n", "N", "x", "X", "[", "]"]);
    let want = [
        Open { new: true },
        Hints { new: true },
        Find,
        FindNext { forward: true },
        FindNext { forward: false },
        TabClose,
        TabReopen,
        TabPrev,
        TabNext,
    ];
    assert_eq!(got, want);
}

#[test]
fn tab_counts() {
    use Vim::*;
    assert_eq!(run(&["g", "t"]), [Pending, TabNext]);
    assert_eq!(run(&["g", "T"]), [Pending, TabPrev]);
    assert_eq!(run(&["3", "g", "t"]), [Nothing, Pending, TabGo(3)]);
    assert_eq!(
        run(&["1", "0", "g", "t"]),
        [Nothing, Nothing, Pending, TabGo(10)]
    );
    assert_eq!(run(&["0"]), [Pass], "a lone 0 is the page's");
    let dropped = run(&["3", "j", "g", "t"]);
    assert_eq!(
        dropped,
        [Nothing, Lines(1), Pending, TabNext],
        "another key drops a count"
    );
}

#[test]
fn prefixes() {
    use Vim::*;
    assert_eq!(run(&["g", "g"]), [Pending, Top]);
    assert_eq!(run(&["g", "i", "j"]), [Pending, FocusInput, Lines(1)]);
    assert_eq!(
        run(&["g", "e", "g", "u"]),
        [Pending, EditUrl { new: false }, Pending, Up]
    );
    assert_eq!(run(&["g", "E"]), [Pending, EditUrl { new: true }]);
    assert_eq!(run(&["y", "y"]), [Pending, CopyUrl]);
    assert_eq!(run(&["g", "z", "j"]), [Pending, Nothing, Lines(1)]);
}

#[test]
fn everything_else_goes_to_the_page() {
    let mut v = VimKeys::default();
    assert_eq!(v.feed(Some(" "), false), Vim::Pass);
    assert_eq!(v.feed(None, false), Vim::Pass, "Enter, arrows");
    assert_eq!(v.feed(Some("j"), true), Vim::Pass, "Ctrl-j");
    v.feed(Some("g"), false);
    assert_eq!(
        v.feed(None, false),
        Vim::Nothing,
        "Esc after g only cancels it"
    );
    assert_eq!(v.feed(Some("q"), false), Vim::Pass);
}

#[test]
fn up_one_level() {
    let up = |u| parent_url(u);
    assert_eq!(
        up("https://docs.rs/serde/latest/serde/").as_deref(),
        Some("https://docs.rs/serde/latest/")
    );
    assert_eq!(
        up("https://docs.rs/serde?x=1#f").as_deref(),
        Some("https://docs.rs/")
    );
    assert_eq!(up("https://docs.rs/"), None);
    assert_eq!(
        up("https://docs.rs/?q=1").as_deref(),
        Some("https://docs.rs/")
    );
    assert_eq!(up("about:blank"), None);
}

#[test]
fn zoom_steps() {
    assert_eq!(zoom_step(0.8, "=", 0.8), Some(0.9));
    assert_eq!(zoom_step(0.8, "-", 0.8), Some(0.75));
    assert_eq!(zoom_step(1.3, "0", 0.8), Some(0.8));
    assert_eq!(zoom_step(2.0, "+", 0.8), Some(2.0));
    assert_eq!(zoom_step(0.8, "x", 0.8), None);
}

#[test]
fn counts_and_prefixes_as_before() {
    use Vim::*;
    assert_eq!(run(&["3", "y", "y"]), [Nothing, Pending, CopyUrl]);
    assert_eq!(
        run(&["3", "y", "g", "t"]),
        [Nothing, Pending, Nothing, Pass]
    );
    assert_eq!(run(&["3", "g", "g"]), [Nothing, Pending, Top]);
    assert_eq!(run(&["y", "g", "g"]), [Pending, Nothing, Pending]);
    assert_eq!(run(&["g", "3", "j"]), [Pending, Nothing, Lines(1)]);
    assert_eq!(run(&["2", "]"]), [Nothing, TabNext]);
    assert_eq!(run(&["jj", "é"]), [Pass, Pass]);
    let mut v = VimKeys::default();
    v.feed(Some("g"), false);
    assert_eq!(v.feed(Some("g"), true), Nothing, "Ctrl after a prefix");
    v.feed(Some("4"), false);
    v.reset();
    assert_eq!(v.feed(Some("g"), false), Pending);
    assert_eq!(v.feed(Some("t"), false), TabNext, "reset drops the count");
}

#[test]
fn chords_by_name() {
    use Chord::*;
    let c = |key, ctrl| find(CHORDS, &chord_name(key, ctrl));
    let got = ["l", "t", "r", "c", "v", "=", "+", "-", "0"].map(|key| c(key, true));
    let want = [Address, NewTab, Reload, Copy, Paste, Zoom, Zoom, Zoom, Zoom];
    assert_eq!(got, want.map(Some));
    assert_eq!(c("f5", false), Some(Reload));
    assert_eq!(
        (c("r", false), c("x", true), c("f5", true)),
        (None, None, None)
    );
    let names: Vec<_> = groups().iter().map(|g| g.0).collect();
    assert_eq!(names, ["Page", "Address and tabs"]);
}
