//! The wire's round trips and the text helpers, as table tests.

use std::io;

use crate::*;

#[test]
fn cmd_round_trip() {
    let cmds = [
        Cmd::Open {
            id: 1,
            url: "https://docs.rs".into(),
            w: 640,
            h: 480,
            scale: 2.0,
        },
        Cmd::Key {
            id: 1,
            kind: KeyKind::Char,
            code: 0x41,
            ch: 'a' as u16,
            mods: mods::SHIFT,
        },
        Cmd::Mouse {
            id: 2,
            x: 3,
            y: 4,
            button: Some(Button::Left),
            up: false,
            clicks: 1,
            mods: 0,
        },
        Cmd::Js {
            id: 1,
            code: "console.log(\"a\\nb\")".into(),
        },
        Cmd::Rate { id: 1, fps: 10 },
        Cmd::JsFocused {
            id: 1,
            code: "1".into(),
        },
        Cmd::Quit,
    ];
    let mut buf = Vec::new();
    for c in &cmds {
        write_cmd(&mut buf, c).unwrap();
    }
    let mut r = io::Cursor::new(buf);
    for c in &cmds {
        assert_eq!(read_cmd(&mut r).unwrap().as_ref(), Some(c));
    }
    assert_eq!(read_cmd(&mut r).unwrap(), None);
}

#[test]
fn copied_text_round_trips() {
    let e = Event::Reply {
        id: 3,
        tag: "copy".into(),
        text: "a\nb \u{1F600}".into(),
    };
    let mut buf = Vec::new();
    write_event(&mut buf, &e, None).unwrap();
    let (got, px) = read_event(&mut io::Cursor::new(buf)).unwrap().unwrap();
    assert_eq!(got, e);
    assert!(px.is_empty());
}

#[test]
fn frames_carry_their_pixels() {
    let mut buf = Vec::new();
    write_event(
        &mut buf,
        &Event::Url {
            id: 1,
            url: "https://a.b/\n".into(),
        },
        None,
    )
    .unwrap();
    let px: Vec<u8> = (0..2 * 3 * 4).map(|i| i as u8).collect();
    write_event(
        &mut buf,
        &Event::Frame {
            id: 1,
            w: 2,
            h: 3,
            rect: None,
        },
        Some(&px),
    )
    .unwrap();
    // a frame's bytes may contain '\n' (10): they must not be read as a line
    write_event(
        &mut buf,
        &Event::Title {
            id: 1,
            title: "t".into(),
        },
        None,
    )
    .unwrap();
    let mut r = io::Cursor::new(buf);
    assert_eq!(
        read_event(&mut r).unwrap().unwrap().0,
        Event::Url {
            id: 1,
            url: "https://a.b/\n".into()
        }
    );
    let (e, p) = read_event(&mut r).unwrap().unwrap();
    assert_eq!(
        e,
        Event::Frame {
            id: 1,
            w: 2,
            h: 3,
            rect: None
        }
    );
    assert_eq!(p, px);
    assert_eq!(
        read_event(&mut r).unwrap().unwrap().0,
        Event::Title {
            id: 1,
            title: "t".into()
        }
    );
    assert!(read_event(&mut r).unwrap().is_none());
}

#[test]
fn a_rect_frame_carries_only_its_rows() {
    let e = Event::Frame {
        id: 1,
        w: 100,
        h: 50,
        rect: Some([10, 5, 3, 2]),
    };
    assert_eq!(e.pixel_len(), Some(24));
    let mut buf = Vec::new();
    write_event(&mut buf, &e, Some(&[7; 24])).unwrap();
    let (back, px) = read_event(&mut io::BufReader::new(&buf[..]))
        .unwrap()
        .unwrap();
    assert_eq!((back, px.len()), (e, 24));
    // an old-style line (no rect) is a whole frame
    let old: Event = serde_json::from_str(r#"{"e":"frame","id":1,"w":2,"h":3}"#).unwrap();
    assert_eq!(old.pixel_len(), Some(24));
}

#[test]
fn truncated_frame_is_an_error() {
    let mut buf = Vec::new();
    write_event(
        &mut buf,
        &Event::Frame {
            id: 1,
            w: 4,
            h: 4,
            rect: None,
        },
        Some(&[0; 10]),
    )
    .unwrap();
    assert!(read_event(&mut io::Cursor::new(buf)).is_err());
}

#[test]
fn virtual_keys() {
    assert_eq!(vk("a"), Some(0x41));
    assert_eq!(vk("Z"), Some(0x5A));
    assert_eq!(vk("7"), Some(0x37));
    assert_eq!(vk("enter"), Some(0x0D));
    assert_eq!(vk("f5"), Some(0x74));
    assert_eq!(vk("f12"), Some(0x7B));
    assert_eq!(vk("/"), Some(0xBF));
    assert_eq!(vk("down"), Some(0x28));
    assert_eq!(vk("fn"), None);
}

#[test]
fn urls() {
    assert_eq!(normalize_url("docs.rs"), "https://docs.rs");
    assert_eq!(normalize_url("  https://x.y/z "), "https://x.y/z");
    assert_eq!(normalize_url("localhost:8080/a"), "http://localhost:8080/a");
    assert_eq!(normalize_url("127.0.0.1:3000"), "http://127.0.0.1:3000");
    assert_eq!(normalize_url("/tmp/a.html"), "file:///tmp/a.html");
    assert_eq!(
        normalize_url("rust gpui"),
        "https://duckduckgo.com/?q=rust+gpui"
    );
    assert_eq!(normalize_url("c++"), "https://duckduckgo.com/?q=c%2B%2B");
    assert_eq!(normalize_url("about:blank"), "about:blank");
    assert_eq!(normalize_url(""), "about:blank");
}

#[test]
fn js_strings_are_quoted() {
    assert_eq!(js_string("a\"b\n"), "\"a\\\"b\\n\"");
}

#[test]
fn resize_and_show_repaint() {
    // Alt-f and back: 2313 then 1150 CSS px wide; each must ask for a paint
    assert_eq!(
        Cmd::Resize {
            id: 1,
            w: 2313,
            h: 1238,
            scale: 1.6
        }
        .repaints(),
        Some(1)
    );
    assert_eq!(
        Cmd::Resize {
            id: 1,
            w: 1150,
            h: 1238,
            scale: 1.6
        }
        .repaints(),
        Some(1)
    );
    assert_eq!(
        Cmd::Hidden {
            id: 2,
            hidden: false
        }
        .repaints(),
        Some(2)
    );
    // a hidden browser paints nothing; input repaints by itself
    assert_eq!(
        Cmd::Hidden {
            id: 2,
            hidden: true
        }
        .repaints(),
        None
    );
    assert_eq!(Cmd::Focus { id: 1, on: true }.repaints(), None);
    assert_eq!(Cmd::Rate { id: 1, fps: 8 }.repaints(), None);
}

#[test]
fn favicons_and_new_tabs_cross_the_pipe() {
    let png = [0x89u8, b'P', b'N', b'G', 0, 255, 16];
    assert_eq!(unhex(&hex(&png)).as_deref(), Some(&png[..]));
    assert_eq!(unhex("abc"), None);
    assert_eq!(unhex("zz"), None);
    for e in [
        Event::Favicon {
            id: 3,
            png: hex(&png),
        },
        Event::NewTab {
            id: 3,
            url: "https://a.b".into(),
            foreground: true,
        },
    ] {
        let mut out = Vec::new();
        write_event(&mut out, &e, None).unwrap();
        assert_eq!(read_event(&mut out.as_slice()).unwrap().unwrap().0, e);
    }
}
