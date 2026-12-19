//! Tests of `state`: typing narrows, keys move and pick, new rows keep the selection.

use super::item::{Go, Item, Kind};
use super::state::{Key, Out, Picker};

fn rows(n: usize) -> Vec<Item> {
    (0..n)
        .map(|i| {
            Item::new(
                Kind::File,
                format!("f{i}.rs"),
                String::new(),
                Go::Agent(valerie_proto::AgentId {
                    host: String::new(),
                    pid: i as u32,
                }),
            )
        })
        .collect()
}

fn press(p: &mut Picker, keys: &str) -> Out {
    let mut out = Out::Stay;
    for k in keys.split(' ') {
        let (ctrl, alt, key) = match k.split_once('-') {
            Some(("C", key)) => (true, false, key),
            Some(("A", key)) => (false, true, key),
            _ => (false, false, k),
        };
        let text = (key.chars().count() == 1).then_some(key);
        out = p.key(Key {
            key,
            text,
            ctrl,
            alt,
        });
    }
    out
}

fn picked(out: Out) -> Option<String> {
    match out {
        Out::Pick(it) => Some(it.label),
        _ => None,
    }
}

#[test]
fn rows_read_again_keep_the_selection_and_their_place() {
    let mut p = Picker::new(rows(4), "!");
    let past =
        |label: &str| Item::new(Kind::Past, label.into(), String::new(), Go::Help("".into()));
    p.replace(Kind::Past, vec![past("one"), past("two")]);
    p.items.extend(rows(1));
    press(&mut p, "down");
    assert_eq!(p.selected().map(|i| i.label.as_str()), Some("two"));
    p.replace(Kind::Past, vec![past("new"), past("one"), past("two")]);
    assert_eq!(p.selected().map(|i| i.label.as_str()), Some("two"));
    let at = |l: &str| p.items.iter().position(|i| i.label == l);
    assert_eq!((at("new"), at("two"), p.items.len()), (Some(4), Some(6), 8));
}

#[test]
fn typing_narrows_and_enter_picks_the_selection() {
    let mut p = Picker::new(rows(30), "");
    assert_eq!(p.ranked.matched, 30);
    press(&mut p, "f 2 5");
    assert_eq!(p.query, "f25");
    assert_eq!(picked(press(&mut p, "enter")), Some("f25.rs".into()));
    press(&mut p, "backspace backspace");
    assert_eq!((p.query.as_str(), p.caret), ("f", 1));
    press(&mut p, "C-u");
    assert_eq!(p.query, "");
    assert_eq!(press(&mut p, "escape"), Out::Close);
    assert_eq!(press(&mut p, "A-a"), Out::Close);
}

#[test]
fn keys_move_the_selection_and_scroll_it_into_view() {
    let mut p = Picker::new(rows(30), "");
    p.set_rows(10);
    press(&mut p, "C-n C-j down");
    assert_eq!(p.sel, 3);
    press(&mut p, "C-p up C-k C-k");
    assert_eq!(p.sel, 0);
    press(&mut p, "pagedown pagedown pagedown");
    assert_eq!((p.sel, p.top), (15, 6));
    press(&mut p, "C-f C-f C-f C-f");
    assert_eq!((p.sel, p.top), (29, 20));
    assert_eq!(picked(press(&mut p, "enter")), Some("f29.rs".into()));
}

#[test]
fn the_caret_edits_in_place() {
    let mut p = Picker::new(rows(3), ">ab cd");
    assert_eq!(p.scope(), Some(Kind::Action));
    press(&mut p, "C-w");
    assert_eq!((p.query.as_str(), p.caret), (">ab ", 4));
    press(&mut p, "home right x");
    assert_eq!((p.query.as_str(), p.caret), (">xab ", 2));
    press(&mut p, "delete");
    assert_eq!(p.query, ">xb ");
    press(&mut p, "end A-backspace x");
    assert_eq!((p.query.as_str(), p.scope()), ("x", None));
}

#[test]
fn new_rows_keep_the_selected_row() {
    let mut p = Picker::new(rows(5), "");
    press(&mut p, "down down");
    let before = p.selected().cloned();
    p.extend(rows(4));
    assert_eq!(p.selected().cloned(), before);
    assert_eq!(p.ranked.matched, 9);
    let mut empty = Picker::new(Vec::new(), "");
    assert_eq!(press(&mut empty, "enter"), Out::Stay);
}

#[test]
fn a_selected_query_goes_with_the_first_typed_key_and_stays_on_a_move() {
    for (keys, query) in [
        ("w", "w"),
        ("backspace", ""),
        ("end x", "demo-longx"),
        ("home x", "xdemo-long"),
        ("w a", "wa"),
    ] {
        let mut p = Picker::new(Vec::new(), "demo-long");
        p.all = true;
        press(&mut p, keys);
        assert_eq!((p.query.as_str(), p.all), (query, false), "{keys}");
    }
}

#[test]
fn marked_places_survive_filtering_and_quickfix_includes_offscreen_rows() {
    let file = |i: usize| Item::file(std::path::Path::new("/tmp"), format!("/tmp/{i}.rs").into());
    let mut p = Picker::new((0..2005).map(file).collect(), "");
    assert!(matches!(press(&mut p, "C-q"), Out::Quickfix(rows) if rows.len() == 2005));
    press(&mut p, "tab");
    assert_eq!(p.sel, 1);
    p.set_query("92".into(), 2);
    assert_eq!(press(&mut p, "enter"), Out::Pick(file(0)));
    press(&mut p, "tab");
    assert!(matches!(press(&mut p, "enter"), Out::Quickfix(rows) if rows.len() == 2));
    press(&mut p, "up backtab");
    assert_eq!(press(&mut p, "C-q"), Out::Quickfix(vec![file(0)]));
}

/// Repeat with VALERIE_PICKER_PROFILE=1 and --nocapture to compare identical batches.
#[test]
fn profile_streamed_files() {
    use std::time::Instant;
    let n = if std::env::var_os("VALERIE_PICKER_PROFILE").is_some() {
        40_000
    } else {
        600
    };
    for query in ["/", "/src", "/xzz"] {
        let mut batches = Vec::new();
        for base in (0..n).step_by(200) {
            let items = (base..base + 200).map(|i| {
                let path = format!("/repo/crate{}/src/feature_{i}.rs", i % 17);
                Item::file(std::path::Path::new("/repo"), path.into())
            });
            batches.push(items.collect::<Vec<_>>());
        }
        let mut picker = Picker::new(Vec::new(), query);
        let start = Instant::now();
        for batch in batches {
            picker.extend(batch);
        }
        let stream = start.elapsed();
        let start = Instant::now();
        for s in ["/s", "/sr", "/src", "/srcf", "/srcf1"] {
            picker.set_query(s.into(), s.len());
        }
        eprintln!(
            "picker {n} {query} stream {stream:?}, five edits {:?}",
            start.elapsed()
        );
        assert_eq!(
            picker.ranked,
            super::rank::Query::new("/srcf1").rank(&picker.items)
        );
    }
}

#[test]
fn streamed_ranking_matches_a_full_sort_across_the_cutoff() {
    let items = rows(5400);
    for query in ["", "/", "/f", "/f2", "/f5 !50", "/.rs$", "@", "*none"] {
        let mut p = Picker::new(Vec::new(), query);
        for batch in items.chunks(317) {
            p.extend(batch.to_vec());
            let mut q = super::rank::Query::new(query);
            let mut all = q.rank_limit(&p.items, usize::MAX);
            all.rows.truncate(super::rank::MAX);
            assert_eq!(p.ranked.rows, all.rows, "query {query}");
            assert_eq!((p.ranked.matched, p.ranked.total), (all.matched, all.total));
        }
    }
}

#[test]
fn remote_refresh_drops_deleted_marks_and_keeps_the_surviving_selection() {
    let file = |name: &str| Item::file(std::path::Path::new("/p"), format!("/p/{name}").into());
    let mut picker = Picker::new(vec![file("old"), file("keep")], "/");
    picker.mark(1);
    picker.refresh_files(vec![file("keep"), file("renamed")]);
    assert_eq!(picker.selected(), Some(&file("keep")));
    assert!(picker.marks.is_empty());
    assert_eq!(picker.ranked.matched, 2);
    picker.refresh_files(Vec::new());
    assert!(picker.selected().is_none());
    assert_eq!(picker.ranked.total, 0);
}
