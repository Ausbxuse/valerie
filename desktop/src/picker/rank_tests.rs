//! Picker ranking, narrowing and equivalence between large searches and sequential scoring.
use super::*;
use crate::picker::item::Go;

fn rows() -> Vec<Item> {
    let it = |kind, label: &str, detail: &str| {
        Item::new(
            kind,
            label.into(),
            detail.into(),
            Go::Agent(Default::default()),
        )
    };
    vec![
        it(Kind::Column, "todo", "~/org · open now"),
        it(Kind::Agent, "valerie", "~/src/public/valerie · working"),
        it(Kind::Agent, "nix-config", "~/src/nix-config · idle"),
        it(Kind::Action, "Focus left", "the column that way"),
        it(Kind::File, "src/main.rs", "valerie"),
        it(Kind::File, "desktop/src/picker/rank.rs", "valerie"),
        it(Kind::File, "README.md", "valerie"),
        it(Kind::Past, "main.rs tidied", "valerie"),
    ]
}

fn labels(query: &str) -> Vec<String> {
    let items = rows();
    let r = Query::new(query).rank(&items);
    r.rows.iter().map(|&i| items[i].label.clone()).collect()
}

#[test]
fn no_query_keeps_the_order_and_a_prefix_one_kind() {
    assert_eq!(labels("").len(), 7);
    assert_eq!(labels("")[0], "todo");
    assert_eq!(labels("@"), ["valerie", "nix-config"]);
    assert_eq!(labels(">"), ["Focus left"]);
    assert_eq!(labels("# "), ["todo"]);
}

#[test]
fn fuzzy_matches_rank_best_first() {
    assert_eq!(labels("rank")[0], "desktop/src/picker/rank.rs");
    assert_eq!(labels("/main"), ["src/main.rs"]);
    assert_eq!(labels("@nix"), ["nix-config"]);
    assert_eq!(labels(">fl"), ["Focus left"]);
    // an action by a piece of what it does, never fuzzily
    assert_eq!(labels(">that way"), ["Focus left"]);
    assert!(labels(">tcw").is_empty());
    // the detail matches too: an agent by its folder, a column by its place
    assert_eq!(labels("@public"), ["valerie"]);
    assert!(labels("zzqx").is_empty());
}

#[test]
fn fzf_syntax_and_smart_case() {
    assert_eq!(labels("/^src"), ["src/main.rs"]);
    assert_eq!(labels("/.md$"), ["README.md"]);
    assert_eq!(labels("/rs !main"), ["desktop/src/picker/rank.rs"]);
    assert_eq!(labels("/readme"), ["README.md"]);
    assert!(labels("/Readme").is_empty());
}

#[test]
fn hits_are_the_matched_chars() {
    let items = rows();
    let mut q = Query::new("@vl");
    assert_eq!(q.hits(&items[1]), [0, 2]);
    assert!(q.hits(&items[0]).is_empty());
    let r = q.rank(&items);
    assert_eq!((r.matched, r.total), (1, 2), "one of the two agents");
}

#[test]
fn large_queries_and_followup_batches_match_sequential_ranking() {
    use crate::picker::state::Picker;
    use std::path::Path;
    let file = |i| {
        let path = format!("/repo/module_{}/src/file_{i}.rs", i % 9);
        Item::file(Path::new("/repo"), path.into())
    };
    let mut items = rows();
    items.extend((0..16_241).map(file));
    let mut picker = Picker::new(items, "/");
    for query in [
        "/s",
        "/src",
        "/srcf",
        "/srcf164",
        "/srcf1640",
        "/srcf16400",
        "/srcf16400 !file",
        "/^module_2",
        "/.rs$",
        "/Readme",
        "/readme",
        "/readmeX",
        "/z",
        "/zz",
        ">",
        ">that way",
        "@nix",
        "file",
        "",
    ] {
        picker.set_query(query.to_string(), query.len());
        assert_eq!(
            picker.ranked,
            Query::new(query).rank(&picker.items),
            "{query}"
        );
    }
    picker.set_query("/file".into(), 5);
    picker.click(170);
    let selected = picker.selected().cloned();
    picker.extend((16_241..16_721).map(file).collect());
    assert_eq!(picker.ranked, Query::new("/file").rank(&picker.items));
    assert_eq!(picker.selected(), selected.as_ref());
}

#[test]
fn narrowing_after_cutoff_recovers_late_matches() {
    let mut files = vec![Item::new(Kind::File, "a".into(), String::new(), Go::Column(0)); MAX + 1];
    files.push(Item::new(
        Kind::File,
        "abc.rs".into(),
        String::new(),
        Go::Column(1),
    ));
    let first = Query::new("/a").rank(&files);
    assert_eq!(first.matched, MAX + 2);
    assert!(first.refine(&files, "/a", "/ab").is_none());
    let narrow = search("/ab", &files);
    assert_eq!(narrow.rows, [MAX + 1]);
    assert_eq!(
        narrow.refine(&files, "/ab", "/abc").unwrap(),
        search("/abc", &files)
    );
    assert!(narrow.refine(&files, "/ab", "/ab$").is_none());
    assert!(narrow.refine(&files, "/ab", "/a").is_none());
}
