//! Tests of the ext chrome state: recorded-shape cmdline, message and popupmenu calls in, state out.

use rmpv::Value;

use super::{Cmdline, Ext, Menu, Message};

fn v(s: &str) -> Value {
    Value::from(s)
}

fn a(items: Vec<Value>) -> Value {
    Value::Array(items)
}

/// `[[attr, text, hl_id], …]`.
fn chunks(texts: &[&str]) -> Value {
    a(texts
        .iter()
        .map(|t| a(vec![Value::Map(vec![]), v(t), 0.into()]))
        .collect())
}

#[test]
fn cmdline_shows_moves_and_hides() {
    let mut e = Ext::default();
    let show = [
        chunks(&["ec", "ho"]),
        4.into(),
        v(":"),
        v(""),
        0.into(),
        1.into(),
    ];
    assert!(e.event("cmdline_show", &show));
    let want = Cmdline {
        firstc: ":".into(),
        prompt: String::new(),
        text: "echo".into(),
        pos: 4,
        level: 1,
    };
    assert_eq!(e.cmdline.as_ref(), Some(&want));
    e.event("cmdline_pos", &[2.into(), 1.into()]);
    assert_eq!(e.cmdline.as_ref().map(|c| c.pos), Some(2));
    e.event("cmdline_hide", &[1.into(), false.into()]);
    assert_eq!(e.cmdline, None);
}

#[test]
fn messages_keep_the_last_until_cleared() {
    type Case<'a> = (&'a str, &'a [&'a str], Option<(&'a str, &'a str)>);
    let cases: Vec<Case> = vec![
        ("echo", &["hi"], Some(("echo", "hi"))),
        (
            "emsg",
            &["E492: ", "Not an editor command"],
            Some(("emsg", "E492: Not an editor command")),
        ),
        ("return_prompt", &["Press ENTER"], None),
        ("echo", &["  "], None),
    ];
    for (kind, text, want) in cases {
        let mut e = Ext::default();
        e.event("msg_show", &[v(kind), chunks(text), false.into()]);
        let want = want.map(|(k, t)| Message {
            kind: k.into(),
            text: t.into(),
            command: None,
        });
        assert_eq!(e.message, want, "{kind} {text:?}");
    }
    let mut e = Ext::default();
    e.event("msg_show", &[v("emsg"), chunks(&["E1"]), false.into()]);
    assert!(e.message.as_ref().is_some_and(Message::is_error));
    e.message.take();
    assert_eq!(e.message, None);
    e.event("msg_show", &[v("wmsg"), chunks(&["W"]), false.into()]);
    assert!(e.message.as_ref().is_some_and(Message::is_warning));
    e.event("msg_clear", &[]);
    assert!(e.message.is_some(), "what nvim said stays its time");
}

#[test]
fn popupmenu_shows_selects_and_hides() {
    let mut e = Ext::default();
    let items = a(vec![
        a(vec![v("alpha"), v("w"), v(""), v("")]),
        a(vec![v("alps"), v(""), v("[B]"), v("")]),
    ]);
    e.event(
        "popupmenu_show",
        &[items, (-1).into(), 3.into(), 7.into(), 1.into()],
    );
    let want = Menu {
        items: vec![
            ("alpha".into(), "w".into(), String::new()),
            ("alps".into(), String::new(), "[B]".into()),
        ],
        selected: None,
        at: (3, 7),
        on_cmdline: false,
    };
    assert_eq!(e.menu.as_ref(), Some(&want));
    e.event("popupmenu_select", &[1.into()]);
    assert_eq!(e.menu.as_ref().and_then(|m| m.selected), Some(1));
    e.event("popupmenu_select", &[(-1).into()]);
    assert_eq!(e.menu.as_ref().and_then(|m| m.selected), None);
    e.event("popupmenu_hide", &[]);
    assert_eq!(e.menu, None);
    let wild = [a(vec![]), 0.into(), 0.into(), 5.into(), (-1).into()];
    e.event("popupmenu_show", &wild);
    assert!(e.menu.as_ref().is_some_and(|m| m.on_cmdline));
}

#[test]
fn other_events_are_not_ext() {
    let mut e = Ext::default();
    assert!(!e.event("grid_line", &[]));
    assert!(e.event("msg_ruler", &[]));
    assert_eq!(e, Ext::default());
}

#[test]
fn a_typed_command_s_output_names_it() {
    let mut e = Ext::default();
    let run = |e: &mut Ext, kind: &str, aborted: bool| {
        let at = [4.into(), v(":"), v(""), 0.into(), 1.into()];
        let mut show = vec![chunks(&["pwd"])];
        show.extend(at);
        e.event("cmdline_show", &show);
        e.event("cmdline_hide", &[1.into(), aborted.into()]);
        let no = Value::from(false);
        let msg = [v(kind), chunks(&["/x"]), no.clone(), no.clone(), no];
        let mut msg = msg.to_vec();
        msg.extend([1.into(), v("typed_cmd")]);
        e.event("msg_show", &msg);
        e.message.take().and_then(|m| m.command)
    };
    assert_eq!(run(&mut e, "lua_print", false).as_deref(), Some(":pwd"));
    assert_eq!(run(&mut e, "bufwrite", false), None);
}

#[test]
fn recording_and_pending_keys_are_read() {
    let mut e = Ext::default();
    e.event("msg_showmode", &[chunks(&["-- INSERT --", "recording @q"])]);
    e.event("msg_showcmd", &[chunks(&["<20>f"])]);
    assert_eq!(e.recording(), Some('q'));
    assert_eq!(e.pending().as_deref(), Some("␣f"));
    e.event("msg_showcmd", &[chunks(&[])]);
    assert_eq!((e.pending(), Ext::default().recording()), (None, None));
}

#[test]
fn several_lines_no_command_asked_for_are_the_first_and_a_count_in_the_header() {
    let said = |command: Option<&str>| Message {
        kind: "echo".into(),
        text: "\n[Copilot.lua] Status:\nOffline\n".into(),
        command: command.map(str::to_owned),
    };
    assert!(said(None).in_header());
    assert_eq!(said(None).first(), ("[Copilot.lua] Status:", 1));
    assert!(!said(Some(":ls")).in_header());
}
