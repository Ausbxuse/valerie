//! Theme overrides: colours in every spelling, a token by another's name, nested tables, unknown
//! tokens and bad colours skipped, each kind's colours on its own theme only.

use super::*;

#[test]
fn colours_in_every_spelling() {
    let mut t = Theme::dark();
    assert_eq!(colour(&mut t, "#ff0000"), Some(hex(0xff0000, 1.0)));
    assert_eq!(colour(&mut t, "#f00"), Some(hex(0xff0000, 1.0)));
    assert_eq!(colour(&mut t, "#ff0000@0.5"), Some(hex(0xff0000, 0.5)));
    assert_eq!(colour(&mut t, "blue"), Some(t.blue));
    assert_eq!(colour(&mut t, "#ff00"), None);
    assert_eq!(colour(&mut t, "nope"), None);
}

#[test]
fn a_theme_file_over_its_own_theme() {
    let file = "accent = \"blue\"\ntext = \"#123456\"\nred = \"#xyz\"\nzzz = \"#fff\"\n[bar]\nfg = \"#abc\"\n";
    let dark = read(Some(file));
    assert_eq!(dark.len(), 5);
    assert!(read(Some("not = = toml")).is_empty());
    *OVERRIDES.write().unwrap() = (dark, Vec::new());
    let mut t = Theme::dark();
    let (red, blue) = (t.red, t.blue);
    apply(&mut t);
    let mut light = Theme::light();
    let before = light.accent;
    apply(&mut light);
    *OVERRIDES.write().unwrap() = Default::default();
    assert_eq!(t.accent, blue);
    assert_eq!(t.text, hex(0x123456, 1.0));
    assert_eq!(t.bar_fg, hex(0xaabbcc, 1.0));
    assert_eq!(t.red, red, "a bad colour keeps the built-in");
    assert_eq!(
        light.accent, before,
        "dark's colours stay off the light theme"
    );
}
