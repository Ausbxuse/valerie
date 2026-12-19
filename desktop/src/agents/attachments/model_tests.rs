//! Table tests for the attachments' rules: what a paste becomes, removal, the sent message.

use std::path::PathBuf;
use std::sync::Arc;

use super::model::{Attachments, Draft, Item, Paste, is_image, line_count, paste};

#[test]
fn a_paste_types_becomes_cards_or_one_big_card() {
    let long = "x\n".repeat(500);
    let cases: Vec<(&str, Paste)> = vec![
        ("hello", Paste::Type),
        (
            "file:///tmp/a%20b.png",
            Paste::Files(vec!["/tmp/a b.png".into()]),
        ),
        (
            "file:///a.rs\nfile:///b.md\n",
            Paste::Files(vec!["/a.rs".into(), "/b.md".into()]),
        ),
        ("see file:///a.rs", Paste::Type),
        (&long, Paste::Big),
    ];
    for (text, want) in cases {
        assert_eq!(paste(text), want, "{text:?}");
    }
}

#[test]
fn backspace_at_the_start_takes_the_last_card_and_x_any() {
    let mut a = Attachments::default();
    a.add(Item::File("/a".into()));
    a.add(Item::Pasted("p".into()));
    a.add(Item::File("/a".into()));
    assert_eq!(a.items.len(), 2, "the same card twice is one");
    assert!(!a.backspace(3));
    assert!(a.backspace(0));
    assert_eq!(a.items, vec![Item::File("/a".into())]);
    a.remove(5);
    a.remove(0);
    assert!(a.is_empty() && !a.backspace(0));
}

#[test]
fn the_message_holds_words_files_and_pastes_and_hands_over_pictures() {
    let png = Arc::new(vec![1u8, 2]);
    let mut a = Attachments::default();
    a.add(Item::Image(png.clone()));
    a.add(Item::File(PathBuf::from("/w/src/main.rs")));
    a.add(Item::Pasted("one\ntwo\n".into()));
    let (text, images) = a.take("Fix this  ");
    assert_eq!(images, vec![png.clone()]);
    let want = "Fix this\n\nContext:\n- `/w/src/main.rs`\n\nPasted text (2 lines):\n```text\none\ntwo\n```";
    assert_eq!(text, want);
    assert!(a.is_empty());

    a.add(Item::Image(png));
    assert_eq!(a.take(" ").0, "Please look at the attached images.");
    a.add(Item::Pasted("has ``` inside".into()));
    let (text, _) = a.take("");
    assert!(text.starts_with(
        "Please look at this context.\n\nContext:\n\nPasted text (1 line):\n````text"
    ));
    assert_eq!(a.take("hi"), ("hi".into(), vec![]));
}

#[test]
fn pictures_by_extension_and_lines_counted() {
    assert!(is_image("/a/B.PNG".as_ref()) && is_image("x.jpeg".as_ref()));
    assert!(!is_image("/a/b.rs".as_ref()) && !is_image("/a/png".as_ref()));
    assert_eq!((line_count("a\nb\n"), line_count("")), (2, 1));
}

#[test]
fn a_failed_send_gets_its_pictures_and_cards_back_in_front() {
    let pic = Item::Image(Arc::new(vec![1, 2, 3]));
    let file = Item::File(PathBuf::from("/a.rs"));
    let mut a = Attachments::default();
    a.add(pic.clone());
    a.add(file.clone());
    let kept = Draft {
        typed: "hi".into(),
        items: a.items.clone(),
    };
    let (_, images) = a.take(&kept.typed);
    assert_eq!(images.len(), 1);
    assert!(a.is_empty());
    let later = Item::Pasted("later".into());
    a.add(later.clone());
    a.add(file.clone());
    a.restore(kept.items);
    assert_eq!(a.items, vec![pic, file, later]);
}

#[test]
fn cards_stay_with_the_agent_they_were_added_for() {
    let cmd = Item::Quote("$ ls -la".into(), "total 8".into());
    let mut a = Attachments::default();
    a.add(cmd.clone());
    let kept = a.swap(Vec::new());
    assert!(a.is_empty(), "the next agent's box has none of them");
    assert_eq!(a.swap(kept), Vec::new());
    assert_eq!(a.items, vec![cmd], "back with the first agent");
}
