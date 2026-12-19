//! The sheet's rows: pages wrap, each control steps and holds at its ends, values read in any spelling.

use super::*;
use crate::settings::rows::{GLASS, LONG_COMMAND, REDUCED, THEME, UI_SCALE};

#[test]
fn pages_wrap() {
    assert_eq!(Page::Appearance.step(1), Page::Glass);
    assert_eq!(Page::Appearance.step(-1), Page::Keys);
    assert_eq!(Page::Browser.step(1), Page::Terminal);
    assert_eq!(Page::Keys.step(1), Page::Appearance);
}

#[test]
fn rows_step_and_hold() {
    let cases = [
        (&THEME, None, 1, "dark"),
        (&THEME, Some("light"), 1, "light"),
        (&THEME, Some("\"dark\""), -1, "auto"),
        (&GLASS, Some("blur"), -1, "baked"),
        (&GLASS, Some("zzz"), 1, "baked"),
        (&UI_SCALE, Some("0.9"), 1, "0.95"),
        (&UI_SCALE, None, -1, "0.75"),
        (&UI_SCALE, Some("1.5"), 1, "1.5"),
        (&REDUCED, None, 1, "true"),
        (&REDUCED, Some("1"), 1, "false"),
        (&LONG_COMMAND, None, 1, "110"),
        (&LONG_COMMAND, Some("10"), -1, "0"),
        (&LONG_COMMAND, Some("0"), -1, "0"),
    ];
    for (s, v, by, want) in cases {
        assert_eq!(s.step(v, by), want, "{} {v:?} {by}", s.key);
    }
}

#[test]
fn labels_and_changes() {
    assert_eq!(UI_SCALE.label(None), "80%");
    assert_eq!(UI_SCALE.label(Some("1.0")), "100%");
    assert_eq!(THEME.label(Some("light")), "Light");
    assert_eq!(REDUCED.label(Some("true")), "on");
    assert!(
        !UI_SCALE.changed(Some("0.80")),
        "the default, spelled otherwise"
    );
    assert!(UI_SCALE.changed(Some("1")));
    assert!(!THEME.changed(None));
    assert!((UI_SCALE.fraction(Some("1.125")) - 0.5).abs() < 1e-6);
    assert_eq!(LONG_COMMAND.label(None), "10 s");
    assert_eq!(LONG_COMMAND.label(Some("0")), "only bells");
}

#[test]
fn every_setting_is_named_once() {
    let keys: Vec<_> = all().map(|s| (s.table, s.key)).collect();
    for k in &keys {
        assert_eq!(keys.iter().filter(|x| *x == k).count(), 1, "{k:?}");
    }
    assert!(all().all(|s| s.env.starts_with("VALERIE_") && !s.title.is_empty()));
}
