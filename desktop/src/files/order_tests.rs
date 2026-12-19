//! Tests of the files column's order: yazi.toml, natural order, sorting, hidden files, filter.

use super::*;

fn e(name: &str, dir: bool, mtime: i64) -> Entry {
    Entry {
        name: name.into(),
        is_dir: dir,
        mtime,
        ..Entry::default()
    }
}

fn names(es: &[Entry], opts: &Opts, filter: &str) -> Vec<String> {
    let idx = arrange(es, opts, filter);
    idx.iter().map(|&i| es[i].name.clone()).collect()
}

#[test]
fn the_users_yazi_toml() {
    let text = "[log]\nenabled = false\n\n[mgr]\nlinemode = \"mtime\"\nshow_hidden = true\n\
                sort_by = \"mtime\"  # newest\nsort_dir_first = true\nsort_reverse = true\n\
                sort_sensitive = true\n\n[[open.rules]]\nshow_hidden = false\n";
    let o = Opts::from_yazi_toml(text);
    assert_eq!(o.sort_by, SortBy::Mtime);
    assert_eq!(o.linemode, Linemode::Mtime);
    assert!(o.show_hidden && o.reverse && o.dir_first && o.sensitive);
    assert_eq!(Opts::from_yazi_toml(""), Opts::default());
}

#[test]
fn natural_order() {
    let cases = [
        ("a2", "a10", false, Ordering::Less),
        ("a02", "a2", false, Ordering::Less),
        ("B", "a", false, Ordering::Greater),
        ("B", "a", true, Ordering::Less),
        ("x", "x1", false, Ordering::Less),
    ];
    for (a, b, sens, want) in cases {
        assert_eq!(natural_cmp(a, b, sens), want, "{a} {b} {sens}");
    }
}

#[test]
fn folders_first_then_the_configured_order() {
    let es = [
        e("b10.txt", false, 3),
        e("b2.txt", false, 1),
        e(".env", false, 9),
        e("src", true, 0),
        e("Docs", true, 5),
    ];
    let mut o = Opts::default();
    assert_eq!(names(&es, &o, ""), ["Docs", "src", "b2.txt", "b10.txt"]);
    o.show_hidden = true;
    o.sort_by = SortBy::Mtime;
    o.reverse = true;
    assert_eq!(
        names(&es, &o, ""),
        ["Docs", "src", ".env", "b10.txt", "b2.txt"]
    );
    o.dir_first = false;
    assert_eq!(names(&es, &o, "")[0], ".env");
}

#[test]
fn the_filter_keeps_matching_names() {
    let es = [
        e("main.rs", false, 0),
        e("notes.md", false, 0),
        e("Makefile", false, 0),
    ];
    let o = Opts::default();
    assert_eq!(names(&es, &o, "ma"), ["main.rs", "Makefile"]);
    assert_eq!(names(&es, &o, "M"), ["Makefile"]);
    assert!(names(&es, &o, "zzz").is_empty());
}
