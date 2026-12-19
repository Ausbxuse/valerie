//! Tests of `keys`: single keys, two-key sequences, Esc Esc, and answering a question.

use std::time::{Duration, Instant};

use super::{Act, ESC_STOP, Keys, LINE_PX, Mode};

const IDLE: Mode = Mode {
    asking: false,
    working: false,
};

/// Each key in turn (Ctrl when it starts with "C-"), all at the same instant.
fn acts(keys: &[&str], mode: Mode) -> Vec<Act> {
    let mut k = Keys::default();
    let now = Instant::now();
    keys.iter()
        .map(|key| match key.strip_prefix("C-") {
            Some(key) => k.key(key, true, mode, now),
            None => k.key(key, false, mode, now),
        })
        .collect()
}

#[test]
fn keys_in_the_conversation() {
    use Act::*;
    let table: &[(&[&str], Act)] = &[
        (&["j"], Scroll(LINE_PX)),
        (&["k"], Scroll(-LINE_PX)),
        (&["down"], Scroll(LINE_PX)),
        (&["C-d"], Page(0.5)),
        (&["C-u"], Page(-0.5)),
        (&["C-f"], Screen(1.0)),
        (&["C-b"], Screen(-1.0)),
        (&["C-e"], Scroll(LINE_PX * 3.0)),
        (&["C-y"], Scroll(-LINE_PX * 3.0)),
        (&["g", "g"], Top),
        (&["G"], Bottom),
        (&["i"], Compose),
        (&["a"], Compose),
        (&["z", "a"], Toggle),
        (&["z", "R"], OpenAll),
        (&["z", "b"], Shells),
        (&["z", "M"], CloseAll),
        (&["g", "j"], Scroll(LINE_PX)),
        (&["z", "escape"], None),
        (&["z", "escape", "a"], Compose),
        (&["1"], None),
        (&["escape"], None),
        (&["up"], Scroll(-LINE_PX)),
        (&["pagedown"], Page(1.0)),
        (&["pageup"], Page(-1.0)),
        (&["end"], Bottom),
        (&["home"], Top),
        (&["enter"], Enter),
        (&["A"], Compose),
        (&["o"], Compose),
        (&["p"], Put(true)),
        (&["P"], Put(false)),
        (&["X"], ClearCards),
        (&["z", "o"], Tray(true)),
        (&["z", "c"], Tray(false)),
        (&["z", "z", "a"], Toggle),
        (&["g", "a"], Compose),
        (&["g", "C-d"], Page(0.5)),
        (&["g", "C-d", "g"], None),
        (&["C-x"], None),
        (&["C-j"], None),
        (&["u"], None),
        (&["g"], None),
        (&["z"], None),
        (&["x"], None),
    ];
    for (keys, want) in table {
        assert_eq!(acts(keys, IDLE).last(), Some(want), "{keys:?}");
    }
}

#[test]
fn a_question_takes_digits_j_k_and_enter() {
    use Act::*;
    let asking = Mode {
        asking: true,
        working: false,
    };
    let table: &[(&[&str], Act)] = &[
        (&["2"], Choose("2".into())),
        (&["j"], Move(1)),
        (&["k"], Move(-1)),
        (&["enter"], Answer),
        (&["G"], Bottom),
        (&["g", "g"], Top),
        (&["0"], None),
        (&["9"], Choose("9".into())),
        (&["1"], Choose("1".into())),
        (&["down"], Move(1)),
        (&["up"], Move(-1)),
        (&["i"], Compose),
        (&["z", "a"], Toggle),
        (&["C-d"], Page(0.5)),
        (&["escape"], None),
    ];
    for (keys, want) in table {
        assert_eq!(acts(keys, asking).last(), Some(want), "{keys:?}");
    }
}

#[test]
fn esc_twice_stops_a_working_turn_in_time() {
    let working = Mode {
        asking: false,
        working: true,
    };
    let mut k = Keys::default();
    let t0 = Instant::now();
    assert_eq!(k.key("escape", false, working, t0), Act::Armed);
    let t1 = t0 + Duration::from_millis(400);
    assert_eq!(k.key("escape", false, working, t1), Act::Stop);
    // after a stop, Esc arms afresh
    assert_eq!(k.key("escape", false, working, t1), Act::Armed);
    let late = t1 + ESC_STOP;
    assert_eq!(k.key("escape", false, working, late), Act::Armed);
    // another key in between disarms
    k.key("j", false, working, late);
    assert_eq!(k.key("escape", false, working, late), Act::Armed);
}

#[test]
fn esc_does_nothing_while_idle_or_after_a_prefix() {
    let working = Mode {
        asking: false,
        working: true,
    };
    assert_eq!(acts(&["escape", "escape"], IDLE), [Act::None, Act::None]);
    assert_eq!(acts(&["g", "escape"], working), [Act::None, Act::None]);
    assert_eq!(acts(&["g", "escape", "escape"], working)[2], Act::Armed);
}

#[test]
fn the_reply_box_editing_keys() {
    use crate::agents::composer::{Key::*, edit_key};
    let table = [
        ("backspace", false, Some(Backspace)),
        ("h", true, Some(Backspace)),
        ("delete", false, Some(Delete)),
        ("left", false, Some(Left)),
        ("right", false, Some(Right)),
        ("home", false, Some(Home)),
        ("a", true, Some(Home)),
        ("end", false, Some(End)),
        ("e", true, Some(End)),
        ("w", true, Some(DeleteWord)),
        ("u", true, Some(DeleteLine)),
        ("h", false, None),
        ("w", false, None),
        ("backspace", true, None),
        ("left", true, None),
        ("up", false, None),
        ("enter", false, None),
        ("escape", false, None),
    ];
    for (key, ctrl, want) in table {
        assert_eq!(edit_key(key, ctrl), want, "{key} ctrl={ctrl}");
    }
}

#[test]
fn the_panel_lists_thread_question_and_reply_box() {
    let groups = super::groups();
    let titles: Vec<_> = groups.iter().map(|g| g.0).collect();
    assert_eq!(titles, ["Thread", "Question", "Reply box"]);
    assert!(groups[0].1.contains(&("Ctrl-d".into(), "Half a page down")));
    assert!(groups[0].1.contains(&("gg".into(), "To the top")));
    assert!(groups[0].1.contains(&("Space f a".into(), "Pick an agent")));
}

#[test]
fn space_f_a_picks_an_agent_other_leaders_and_colon_go_to_nvim() {
    use Act::*;
    let table: &[(&[&str], &[Act])] = &[
        (&[" ", "f", "a"], &[None, None, Agents]),
        (&["space", "f", "a"], &[None, None, Agents]),
        (
            &[" ", "f", "x", "j"],
            &[None, None, Leader("<Space>fx".into()), Scroll(LINE_PX)],
        ),
        (&[" ", "escape", "f"], &[None, None, None]),
        (&[" ", "j"], &[None, Leader("<Space>j".into())]),
        (&[" ", "<"], &[None, Leader("<Space><lt>".into())]),
        (&[" ", "enter"], &[None, Leader("<Space><enter>".into())]),
        (&[":"], &[Command]),
        (&[" ", "f", "escape", "G"], &[None, None, None, Bottom]),
    ];
    for (keys, want) in table {
        assert_eq!(acts(keys, IDLE), *want, "{keys:?}");
    }
}

#[test]
fn brackets_p_step_between_prompts() {
    let m = Mode::default();
    assert_eq!(acts(&["[", "p"], m), vec![Act::None, Act::Prompt(false)]);
    assert_eq!(acts(&["]", "p"], m), vec![Act::None, Act::Prompt(true)]);
}
