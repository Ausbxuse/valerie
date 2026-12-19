//! Tests of `pdf`: moving through the stack, zoom keeping the place, the search's hits.

use super::{Effect, Hit, Pdf, turned_box};
use crate::viewers::keys::Cmd;
use crate::viewers::layout::Rotation;

const LETTER: (f32, f32) = (612.0, 792.0);
const VIEW: (f32, f32) = (800.0, 600.0);

fn on(pages: &[usize]) -> Vec<Hit> {
    let hit = |&page: &usize| Hit {
        page,
        boxes: vec![[0.1, 0.2, 0.3, 0.25]],
    };
    pages.iter().map(hit).collect()
}

#[test]
fn hit_boxes_turn_with_the_page() {
    let b = [0.1, 0.2, 0.3, 0.25];
    let cases = [
        (0, [0.1, 0.2, 0.3, 0.25]),
        (90, [0.75, 0.1, 0.8, 0.3]),
        (180, [0.7, 0.75, 0.9, 0.8]),
        (270, [0.2, 0.7, 0.25, 0.9]),
    ];
    for (deg, want) in cases {
        let got = turned_box(b, Rotation(deg));
        let near = got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-6);
        assert!(near, "{deg}: {got:?} != {want:?}");
    }
}

fn three() -> Pdf {
    let mut p = Pdf::new(vec![LETTER; 3]);
    p.set_view(VIEW);
    p
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn pages_sit_in_the_reading_column() {
    let p = three();
    assert!(near(p.lay.width, 576.0));
    assert!(near(p.left(), 112.0));
    assert!(near(p.lay.tops[1], 576.0 * 792.0 / 612.0 + 6.4));
    let mut narrow = three();
    narrow.set_view((300.0, 600.0));
    assert!(near(narrow.lay.width, 300.0), "a narrow view: its width");
}

#[test]
fn keys_move_the_view() {
    let tops = three().lay.tops.clone();
    let bottom = three().lay.total - VIEW.1;
    // (commands, y)
    let check: &[(&[Cmd], f32)] = &[
        (&[Cmd::Scroll(1.0)], 48.0),
        (&[Cmd::Scroll(-3.0)], 0.0),
        (&[Cmd::Screen(0.5)], 300.0),
        (&[Cmd::Bottom], bottom),
        (&[Cmd::Bottom, Cmd::Top], 0.0),
        (&[Cmd::Goto(2)], tops[1]),
        (&[Cmd::Goto(99)], tops[2]),
        (&[Cmd::Page(1)], tops[1]),
        (&[Cmd::Page(1), Cmd::Page(-1)], 0.0),
    ];
    for (cmds, want) in check {
        let mut p = three();
        for c in *cmds {
            assert_eq!(p.apply(c), Effect::None, "{c:?}");
        }
        assert!(near(p.y, *want), "{cmds:?}: {} not {want}", p.y);
    }
}

#[test]
fn zoom_and_rotation_keep_the_page() {
    let mut p = three();
    p.apply(&Cmd::Goto(2));
    p.apply(&Cmd::Zoom(2.0));
    assert!(near(p.lay.width, 1152.0));
    assert!(near(p.y, p.lay.tops[1]), "still at page 2's top");
    p.apply(&Cmd::Pan(9.0, 0.0));
    assert!(near(p.x, 176.0), "pans to the edge: {}", p.x);
    p.apply(&Cmd::ZoomFit);
    assert!(near(p.x, 0.0));
    p.apply(&Cmd::Rotate);
    assert!(near(p.lay.heights[0], 576.0 * 612.0 / 792.0));
    assert_eq!(p.label(), "2/3");
}

#[test]
fn search_goes_from_hit_to_hit() {
    let mut p = three();
    let find = p.apply(&Cmd::Search("x".into(), false));
    let want = Effect::Find {
        query: "x".into(),
        backward: false,
    };
    assert_eq!(find, want);
    p.found("x".into(), on(&[0, 2, 2]), false);
    assert_eq!((p.page(), p.label().as_str()), (0, "1/3 · “x” 1/3"));
    p.apply(&Cmd::SearchNext(false));
    assert_eq!((p.page(), p.label().as_str()), (2, "3/3 · “x” 2/3"));
    p.apply(&Cmd::SearchNext(true));
    p.apply(&Cmd::SearchNext(true));
    assert_eq!(p.label(), "3/3 · “x” 3/3", "wraps to the last");
    p.found("y".into(), on(&[0, 1]), true);
    assert_eq!(p.page(), 1, "backward: the last hit up to here");
    p.found("z".into(), on(&[]), false);
    assert_eq!(p.label(), "2/3 · no “z”");
    p.apply(&Cmd::Clear);
    assert_eq!(p.label(), "2/3");
    assert_eq!(p.apply(&Cmd::Reload), Effect::Reload);
}
