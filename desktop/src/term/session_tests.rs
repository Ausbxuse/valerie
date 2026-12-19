//! Tests of `session`: the attach re-read, held output, layout and pane changes, resize, exit.

use super::{Out, Session, Snapshot};

fn sends(out: &[Out]) -> Vec<&str> {
    out.iter()
        .filter_map(|o| match o {
            Out::Send(s) => Some(s.as_str()),
            _ => None,
        })
        .collect()
}

/// Feeds tmux's lines and gathers what came out.
fn run(s: &mut Session, lines: &[&str]) -> Vec<Out> {
    lines.iter().flat_map(|l| s.line(l.as_bytes())).collect()
}

/// A reply block of this client's, numbered `n`.
fn block(n: u32, body: &[&str]) -> Vec<String> {
    let mut v = vec![format!("%begin 1 {n} 1")];
    v.extend(body.iter().map(|b| b.to_string()));
    v.push(format!("%end 1 {n} 1"));
    v
}

fn feed(data: &[u8]) -> Out {
    Out::Feed(data.to_vec())
}

/// A session past its settings, with their replies in.
fn started() -> (Session, Vec<String>) {
    let mut s = Session::default();
    let out = s.start();
    let lines: Vec<String> = sends(&out).iter().map(|l| l.to_string()).collect();
    for n in 0..super::SETUP.len() as u32 {
        let got = run(
            &mut s,
            &block(n, &[]).iter().map(String::as_str).collect::<Vec<_>>(),
        );
        assert!(got.is_empty());
    }
    (s, lines)
}

fn lines(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

#[test]
fn attach_rereads_then_applies_held_output() {
    let (mut s, sent) = started();
    assert_eq!(sent.len(), 10);
    assert!(sent[9].starts_with("refresh-client -B 'here::"));
    assert_eq!(sent[0], "set -g status off");
    assert!(sent[6].starts_with("capture-pane -p -e -J -S -10000 -E -1"));
    assert_eq!(sent[7], "capture-pane -p -e");
    assert!(sent[8].starts_with("display-message -p '#{pane_id} #{pane_width}"));
    // Before the screen capture: nothing is shown yet, so output is dropped.
    assert!(run(&mut s, &[r"%output %2 early"]).is_empty());
    let mut tmux = block(6, &["old 1", "old 2"]);
    tmux.extend(block(7, &["$ ls", "a b"]));
    tmux.push(r"%output %2 late\015\012".into());
    tmux.push(r"%output %9 other pane".into());
    tmux.extend(block(8, &["%2 80 24 2 3 1 0 1 bar m+1002+1006"]));
    let out = run(&mut s, &lines(&tmux));
    let snap = Snapshot {
        cols: 80,
        rows: 24,
        history: Some(b"old 1\nold 2".to_vec()),
        screen: b"$ ls\na b".to_vec(),
        cursor: (3, 1),
        alternate: false,
        cursor_visible: true,
        cursor_style: 6,
        modes: vec![1002, 1006],
    };
    // A screen with text: the shell has printed, so it may settle.
    let want = vec![Out::Reload(snap), Out::Printed, feed(b"late\r\n")];
    assert_eq!(out, want);
    // From now on the shown pane's output goes straight through.
    let out = run(&mut s, &[r"%output %2 x", r"%output %9 y"]);
    assert_eq!(out, vec![feed(b"x")]);
}

#[test]
fn empty_history_and_alternate_screen() {
    let (mut s, _) = started();
    let mut tmux = block(6, &["first screen line"]);
    tmux.extend(block(7, &["top"]));
    tmux.extend(block(8, &["%1 100 30 0 0 0 1 0 bar m"]));
    let out = run(&mut s, &lines(&tmux));
    let Out::Reload(snap) = &out[0] else {
        panic!("{out:?}")
    };
    assert_eq!(
        snap.history,
        Some(Vec::new()),
        "no scrollback: the clamped line is dropped"
    );
    assert_eq!((snap.cols, snap.rows), (100, 30));
    assert!(snap.alternate && !snap.cursor_visible);
}

#[test]
fn layout_rereads_the_screen_only_and_moves_reread_all() {
    let (mut s, _) = started();
    let out = run(&mut s, &["%layout-change @1 x y *"]);
    assert_eq!(sends(&out).len(), 2);
    assert_eq!(sends(&out)[0], "capture-pane -p -e");
    let out = run(&mut s, &["%window-pane-changed @1 %3"]);
    assert_eq!(sends(&out).len(), 3);
    assert!(sends(&out)[0].contains("-J"));
}

#[test]
fn layout_reread_keeps_history() {
    let (mut s, _) = started();
    let mut tmux = block(6, &["h"]);
    tmux.extend(block(7, &["s"]));
    tmux.extend(block(8, &["%1 80 24 5 0 0 0 1 bar m"]));
    tmux.extend(block(9, &[]));
    tmux.push("%layout-change @1 x y *".into());
    tmux.extend(block(10, &["s2"]));
    tmux.extend(block(11, &["%1 60 20 5 0 0 0 1 bar m"]));
    let out = run(&mut s, &lines(&tmux));
    let reloads: Vec<_> = out
        .iter()
        .filter_map(|o| match o {
            Out::Reload(r) => Some((r.cols, r.history.is_some())),
            _ => None,
        })
        .collect();
    assert_eq!(reloads, [(80, true), (60, false)]);
}

#[test]
fn replies_not_ours_are_skipped_and_failures_drop_the_reread() {
    let (mut s, _) = started();
    let mut tmux = vec!["%begin 1 50 0".to_string(), "%end 1 50 0".into()];
    tmux.extend(block(6, &[]));
    tmux.push("%begin 1 7 1".into());
    tmux.push("%error 1 7 1".into());
    tmux.extend(block(8, &["%1 80 24 0 0 0 0 1 bar m"]));
    assert!(run(&mut s, &lines(&tmux)).is_empty());
}

#[test]
fn resize_only_when_changed() {
    let mut s = Session::default();
    let table = [((80, 24), 1), ((80, 24), 0), ((0, 24), 0), ((81, 24), 1)];
    for ((c, r), n) in table {
        let out = s.resize(c, r);
        assert_eq!(out.len(), n, "{c}x{r}");
    }
    assert_eq!(sends(&s.resize(100, 40)), ["refresh-client -C 100x40"]);
}

#[test]
fn exit_once_then_silent() {
    let mut s = Session::default();
    assert_eq!(run(&mut s, &["%exit"]), vec![Out::Exited]);
    assert!(s.eof().is_empty());
    assert!(s.commands(vec!["send-keys a".into()]).is_empty());
}

#[test]
fn keys_before_the_pane_wait_then_go_in_order() {
    let (mut s, _) = started();
    let typed = [
        vec!["send-keys -l -- e"],
        vec!["send-keys -l -- cho", "send-keys -l -- ' early'"],
        vec!["send-keys Enter"],
    ];
    for batch in &typed {
        let batch = batch.iter().map(|l| l.to_string()).collect();
        assert!(s.commands(batch).is_empty(), "held until the pane is known");
    }
    let mut tmux = block(6, &["h"]);
    tmux.extend(block(7, &["s"]));
    tmux.extend(block(8, &["%1 80 24 1 0 0 0 1 bar m"]));
    let out = run(&mut s, &lines(&tmux));
    assert!(matches!(out[0], Out::Reload(_)));
    assert_eq!(out[1], Out::Printed);
    assert!(sends(&out).is_empty(), "held until the shell settles");
    let want: Vec<&str> = typed.iter().flatten().copied().collect();
    assert_eq!(sends(&s.settled()), want);
    assert_eq!(
        sends(&s.commands(vec!["send-keys a".into()])),
        ["send-keys a"]
    );
}

#[test]
fn a_blank_pane_asks_to_settle_at_its_first_output_once() {
    let (mut s, _) = started();
    assert!(s.commands(vec!["send-keys -l -- echo".into()]).is_empty());
    let mut tmux = block(6, &[]);
    tmux.extend(block(7, &["", ""]));
    tmux.extend(block(8, &["%1 80 24 0 0 0 0 1 bar m"]));
    let out = run(&mut s, &lines(&tmux));
    assert_eq!(out.len(), 1, "the reload only: nothing printed yet");
    let out = run(&mut s, &[r"%output %1 $ "]);
    assert_eq!(out, vec![Out::Printed, feed(b"$ ")]);
    assert_eq!(run(&mut s, &[r"%output %1 x"]), vec![feed(b"x")]);
    assert!(s.commands(vec!["send-keys Enter".into()]).is_empty());
    assert_eq!(
        sends(&s.settled()),
        ["send-keys -l -- echo", "send-keys Enter"]
    );
    assert_eq!(
        sends(&s.commands(vec!["send-keys a".into()])),
        ["send-keys a"]
    );
}

#[test]
fn the_here_subscription_names_the_program_and_folder() {
    let mut s = Session::default();
    let out = run(
        &mut s,
        &["%subscription-changed here $1 @1 0 %1 : vim:/tmp/a b:c"],
    );
    let want = Out::Here {
        program: "vim".into(),
        dir: "/tmp/a b:c".into(),
    };
    assert_eq!(out, vec![want]);
}

#[test]
fn a_mirror_keeps_the_servers_settings_and_aims_at_its_pane() {
    use super::Mirror;
    let m = Mirror {
        pane: "%5".into(),
        window: "@3".into(),
    };
    let mut s = Session::mirror(m);
    let start = s.start();
    let lines = sends(&start);
    assert!(lines.iter().all(|l| !l.starts_with("set")), "{lines:?}");
    assert!(lines.iter().all(|l| !l.starts_with("refresh-client -B")));
    assert_eq!(lines[0], "capture-pane -t %5 -p -e -J -S -10000 -E -1");
    assert_eq!(sends(&s.resize(50, 10)), ["refresh-client -C '@3:50x10'"]);
    assert_eq!(s.size_line(80, 24), "refresh-client -C '@3:80x24'");
}

#[test]
fn a_reread_keeps_the_cursor_the_program_asked_for() {
    for (alternate, shape, want) in [
        (0, "bar", 6),
        (0, "block", 2),
        (1, "underline", 4),
        (0, "default", 0),
        // a tmux that can't tell: the beam at a prompt, a block in a full-screen program
        (0, "?", 0),
        (1, "?", 2),
    ] {
        let (mut s, _) = started();
        let mut tmux = block(6, &[]);
        tmux.extend(block(7, &["$ "]));
        let info = format!("%1 80 24 0 2 0 {alternate} 1 {shape} m @1 a");
        tmux.extend(block(8, &[&info]));
        let out = run(&mut s, &lines(&tmux));
        let Out::Reload(snap) = &out[0] else {
            panic!("{out:?}")
        };
        assert_eq!(snap.cursor_style, want, "{shape}");
    }
}
