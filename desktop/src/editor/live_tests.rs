//! Tests of the note as drawn while edited: the caret's block opened, the caret, the selection.

use super::*;

fn note(s: &str) -> Vec<String> {
    s.lines().map(String::from).collect()
}

fn text(live: &Live, block: usize) -> String {
    block_unit(block, &live.read.blocks[block]).unwrap().text
}

fn live(md: &str, at: At, typing: bool) -> Live {
    let lines = note(md);
    Live::of(
        &Rc::new(Read::of(&lines, None)),
        &lines,
        Some(at),
        typing,
        None,
    )
}

fn spot(block: usize, off: usize, back: usize) -> Option<Spot> {
    Some(Spot::Text { block, off, back })
}

#[test]
fn the_caret_s_line_shows_all_its_marks() {
    let md = "get **six hours** of `sun`";
    let on = |col, typing| {
        let l = live(md, (1, col), typing);
        (text(&l, 0), l.caret)
    };
    assert_eq!(on(0, false), (md.into(), spot(0, 0, 0)));
    assert_eq!(on(7, false), (md.into(), spot(0, 7, 0)));
    assert_eq!(on(0, true).0, md);
    assert_eq!(on(22, true).0, md);
    let l = live("a [site](https://x.org) b", (1, 0), false);
    assert_eq!(text(&l, 0), "a [site](https://x.org) b");
    // the end of the line, past a blank just typed
    let l = live("word ", (1, 5), true);
    assert_eq!((text(&l, 0), l.caret), ("word ".into(), spot(0, 5, 0)));
    let l = live("one \ntwo", (1, 4), true);
    assert_eq!((text(&l, 0), l.caret), ("one \ntwo".into(), spot(0, 4, 0)));
}

#[test]
fn a_line_s_leading_marks_hang_or_open() {
    let l = live("# T\n\n- [ ] tea", (3, 2), false);
    assert_eq!(l.hung, Some((1, "- [ ]".into())));
    assert_eq!((text(&l, 1), l.caret), ("tea".into(), spot(1, 0, 4)));
    let l = live("## Plan\nx", (1, 3), false);
    assert_eq!((text(&l, 0), l.caret), ("## Plan".into(), spot(0, 3, 0)));
    let l = live("a\n\n\nb", (3, 0), true);
    assert_eq!(l.caret, Some(Spot::Gap { after: Some(0) }));
}

#[test]
fn a_paragraph_opens_only_the_caret_s_line() {
    let md = "one *a*\ntwo *b*";
    let l = live(md, (2, 5), true);
    assert_eq!(
        (text(&l, 0), l.caret),
        ("one a\ntwo *b*".into(), spot(0, 11, 0))
    );
    // a selected line shows all of its marks
    let (lines, from) = (note(md), Some(((2, 0), true)));
    let l = Live::of(
        &Rc::new(Read::of(&lines, None)),
        &lines,
        Some((2, 0)),
        false,
        from,
    );
    assert_eq!(text(&l, 0), "one a\ntwo *b*");
}

#[test]
fn typing_in_code_shows_its_source() {
    let l = live("```rs\nlet x;\n```", (2, 3), true);
    assert_eq!(text(&l, 0), "```rs\nlet x;\n```");
    assert_eq!(l.caret, spot(0, 9, 0));
}

#[test]
fn front_matter_and_titled_callouts_are_read() {
    let read = Read::of(&note("---\na: 1\n---\n\n> [!note] Soil\n> Clay."), None);
    assert_eq!(*read.src.at, [(1, 3), (5, 5), (6, 6)]);
    let unit = |i: usize| block_unit(i, &read.blocks[i]).unwrap().text;
    assert_eq!(
        (unit(0).as_str(), unit(1).as_str()),
        ("---\na: 1\n---", "Note Soil")
    );
}

#[test]
fn a_selection_takes_its_last_character_or_whole_lines() {
    let lines = note("one two\n\n- milk\n- tea");
    let read = std::rc::Rc::new(Read::of(&lines, None));
    let picked = |at, from| {
        let s = Live::of(&read, &lines, Some(at), false, Some(from));
        let s = s.picked.unwrap();
        ((s.anchor.unit, s.anchor.off), (s.head.unit, s.head.off))
    };
    assert_eq!(picked((1, 6), ((1, 4), false)), ((0, 4), (0, 7)));
    assert_eq!(picked((1, 0), ((1, 2), false)), ((0, 0), (0, 3)));
    assert_eq!(picked((4, 1), ((1, 3), true)), ((0, 0), (2, 3)));
}

#[test]
fn underscores_open_as_stars_do() {
    let on = |md: &str, col| text(&live(md, (1, col), false), 0);
    for md in [
        "a _x_ b",
        "a __y__ b",
        "a ___z___ b",
        "a ***z*** b",
        "a *x* __y__",
    ] {
        assert_eq!(on(md, 0), md);
    }
    // snake_case is a word, not emphasis
    assert_eq!(on("snake_case_name", 6), "snake_case_name");
    assert_eq!(on("x a_b_c _d_", 0), "x a_b_c _d_");
    // another line of the paragraph stays drawn
    let l = live("one _a_\ntwo __b__", (2, 0), false);
    assert_eq!(text(&l, 0), "one a\ntwo __b__");
}
