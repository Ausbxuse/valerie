//! Tests of the draft's editing model: keys, the preedit, sends, and normal mode's line, end and put.

use super::{Action, Composer, Key};

fn typed(text: &str, cursor: usize) -> Composer {
    Composer {
        text: text.into(),
        cursor,
        preedit: None,
    }
}

/// (text, caret, key, expected text, caret, action)
#[test]
fn keys() {
    use Key::*;
    let table = [
        ("", 0, Enter { shift: false }, "", 0, Action::None),
        ("  \n", 3, Enter { shift: false }, "  \n", 3, Action::None),
        ("hi", 2, Enter { shift: false }, "hi", 2, Action::Send),
        ("hi", 2, Enter { shift: true }, "hi\n", 3, Action::Changed),
        ("hé", 3, Backspace, "h", 1, Action::Changed),
        ("ab", 0, Backspace, "ab", 0, Action::Changed),
        ("日本", 0, Delete, "本", 0, Action::Changed),
        ("a😀b", 5, Left, "a😀b", 1, Action::Changed),
        ("a😀b", 1, Right, "a😀b", 5, Action::Changed),
        ("ab", 2, Right, "ab", 2, Action::Changed),
        ("ab", 1, Char("\u{1b}"), "ab", 1, Action::None),
        ("ab", 1, Char("\t"), "ab", 1, Action::None),
        ("ab", 1, Char("é"), "aéb", 3, Action::Changed),
        ("cd foo/bar", 10, DeleteWord, "cd foo/", 7, Action::Changed),
        ("cd foo/", 7, DeleteWord, "cd foo", 6, Action::Changed),
        ("one two  ", 9, DeleteWord, "one ", 4, Action::Changed),
        ("a\nbcd", 5, DeleteLine, "a\n", 2, Action::Changed),
        ("a\nbcd", 2, Backspace, "abcd", 1, Action::Changed),
        ("abcd\nxy", 7, Up, "abcd\nxy", 2, Action::Changed),
        ("abcd\nxy", 3, Down, "abcd\nxy", 7, Action::Changed),
        ("éé\nab", 4, Down, "éé\nab", 7, Action::Changed),
        ("ab\néé", 7, Up, "ab\néé", 2, Action::Changed),
        ("ab\ncd", 4, Home, "ab\ncd", 3, Action::Changed),
        ("ab\ncd", 1, End, "ab\ncd", 2, Action::Changed),
        ("ab", 1, Paste("x\r\ny\rz"), "ax\ny\nzb", 6, Action::Changed),
        ("ab", 1, Paste("\u{7}"), "ab", 1, Action::None),
        ("ab", 1, Escape, "ab", 1, Action::Leave),
    ];
    for (i, (text, at, key, want, want_at, action)) in table.into_iter().enumerate() {
        let mut c = typed(text, at);
        assert_eq!(c.key(key), action, "case {i}");
        assert_eq!((c.text.as_str(), c.cursor), (want, want_at), "case {i}");
    }
}

#[test]
fn preedit_is_shown_at_the_caret_and_never_in_the_text() {
    let mut c = typed("ab", 1);
    c.set_preedit("你\n好");
    assert_eq!((c.shown().as_str(), c.text.as_str()), ("a你 好b", "ab"));
    assert_eq!(
        c.key(Key::Escape),
        Action::Changed,
        "Esc cancels the preedit only"
    );
    assert_eq!((c.shown().as_str(), c.preedit()), ("ab", ""));
    assert_eq!(c.key(Key::Escape), Action::Leave);
}

#[test]
fn take_empties_and_restore_puts_a_failed_send_back_first() {
    let mut c = typed("hello", 5);
    assert_eq!(c.take(), "hello");
    assert_eq!((c.text.as_str(), c.cursor), ("", 0));
    c.key(Key::Char("new"));
    c.restore("hello".into());
    assert_eq!((c.text.as_str(), c.cursor), ("hello\nnew", 9));
    let mut empty = Composer::default();
    empty.restore("x".into());
    assert_eq!((empty.text.as_str(), empty.cursor), ("x", 1));
}

#[test]
fn normal_mode_line_end_and_put() {
    let c = typed("one\ntwo three\nfour", 6);
    assert_eq!(c.line(), "two three");
    assert_eq!(typed("", 0).line(), "");
    let mut c = typed("ab\ncd", 1);
    c.caret_to_end();
    assert_eq!(c.cursor, 5);
    // (text, caret, clipboard, after, expected text, caret)
    let table = [
        ("ab", 0, "X", true, "aXb", 2),
        ("ab", 0, "X", false, "Xab", 1),
        ("ab", 2, "X", true, "abX", 3),
        ("", 0, "X", true, "X", 1),
        ("aé", 1, "X", true, "aéX", 4),
    ];
    for (i, (text, at, clip, after, want, want_at)) in table.into_iter().enumerate() {
        let mut c = typed(text, at);
        assert_eq!(c.put(clip, after), Action::Changed, "case {i}");
        assert_eq!((c.text.as_str(), c.cursor), (want, want_at), "case {i}");
    }
}

#[test]
fn a_sent_command_leaves_only_the_rest_of_the_draft() {
    // (draft, the token's start, what stays once the menu sent the command)
    for (draft, start, want) in [("/login", 0, ""), ("first /login", 6, "first")] {
        let mut c = typed(draft, draft.len());
        let (left, _) = crate::agents::attach::replace(&c.text, start, c.cursor, "");
        c.keep(&left);
        assert_eq!((c.text.as_str(), c.cursor), (want, want.len()), "{draft}");
    }
}
