//! Which glass, as iter-864 chose it: VALERIE_GLASS, else `[glass] mode` in config.toml (off |
//! baked | compositor; off by default; re-read after each settings write), and compositor mode's
//! opacities (`[glass] window_opacity` / `text_opacity`). Never in the light theme: its backdrop is
//! solid whatever the mode (a wallpaper behind paper turns it mid-grey and the words on it fade).

use std::sync::RwLock;

use gpui::{Hsla, WindowBackgroundAppearance};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Off,
    Baked,
    Compositor,
}

/// Compositor mode: theme colour's opacity where no text is (the backdrop) ...
pub(crate) const ROOT_ALPHA: f32 = 0.70;
/// ... and the least opacity under text (the sheets), over the worst backdrop still >= 10:1
/// for body text and >= 5:1 for text-2.
const TEXT_ALPHA: f32 = 0.86;

/// The mode and (window, text) opacities, as of the last config write.
pub fn mode() -> Mode {
    settings().0
}

fn settings() -> (Mode, f32, f32) {
    type Read = Option<(u64, (Mode, f32, f32))>;
    static AT: RwLock<Read> = RwLock::new(None);
    let (generation, text) = crate::config::text();
    if let Some((g, s)) = *AT.read().unwrap_or_else(|e| e.into_inner())
        && g == generation
    {
        return s;
    }
    let s = read(&text);
    *AT.write().unwrap_or_else(|e| e.into_inner()) = Some((generation, s));
    s
}

fn read(file: &str) -> (Mode, f32, f32) {
    let key = |env: &str, k: &str| std::env::var(env).ok().or_else(|| glass_key(file, k));
    let num = |env, k, d: f32| {
        let v = key(env, k).and_then(|v| v.trim().parse::<f32>().ok());
        v.filter(|v| v.is_finite()).map_or(d, |v| v.clamp(0.0, 1.0))
    };
    let root = num("VALERIE_GLASS_WINDOW_OPACITY", "window_opacity", ROOT_ALPHA);
    let text = num("VALERIE_GLASS_TEXT_OPACITY", "text_opacity", TEXT_ALPHA).max(root);
    (parse(key("VALERIE_GLASS", "mode").as_deref()), root, text)
}

/// `key = value` in the file's `[glass]` table, quotes and comments stripped.
fn glass_key(toml: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in toml
        .lines()
        .map(|l| l.split('#').next().unwrap_or("").trim())
    {
        if line.starts_with('[') {
            inside = line == "[glass]";
        } else if let Some((_, v)) = line
            .split_once('=')
            .filter(|(k, _)| inside && k.trim() == key)
        {
            return Some(v.trim().trim_matches('"').to_string());
        }
    }
    None
}

fn parse(v: Option<&str>) -> Mode {
    match v.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("baked") => Mode::Baked,
        Some("blur" | "compositor" | "on" | "true" | "1") => Mode::Compositor,
        _ => Mode::Off,
    }
}

impl Mode {
    /// The window's surface for `WindowOptions::window_background`.
    pub fn window_background(self) -> WindowBackgroundAppearance {
        match self {
            Mode::Compositor => WindowBackgroundAppearance::Blurred,
            _ => WindowBackgroundAppearance::Opaque,
        }
    }
}

/// The glass drawn under a theme: the mode set, none in light.
pub fn shown(dark: bool) -> Mode {
    shown_of(mode(), dark)
}

fn shown_of(mode: Mode, dark: bool) -> Mode {
    if dark { mode } else { Mode::Off }
}

/// The backdrop under everything: `window_opacity` opaque in compositor mode, solid in light.
pub fn root_bg(backdrop: Hsla, dark: bool) -> Hsla {
    let (mode, root, _) = settings();
    root_over(mode, root, backdrop, dark)
}

pub(crate) fn root_over(mode: Mode, root: f32, backdrop: Hsla, dark: bool) -> Hsla {
    match shown_of(mode, dark) {
        Mode::Compositor => backdrop.opacity(root),
        _ => backdrop,
    }
}

/// A sheet's fill over the backdrop. As iter-864's: a two-tone theme's sheet (its page not its
/// backdrop) is solid, the backdrop alone being the glass; a one-tone dark theme's is topped up in
/// compositor mode so that the two together are `text_opacity` opaque (surfaces().pane).
pub fn sheet_bg(page: Hsla, backdrop: Hsla, dark: bool) -> Hsla {
    let (mode, root, text) = settings();
    sheet_alpha(mode, page != backdrop, dark, root, text).map_or(page, |a| page.opacity(a))
}

/// The sheet's opacity when it is not solid.
fn sheet_alpha(mode: Mode, two_tone: bool, dark: bool, root: f32, text: f32) -> Option<f32> {
    (mode == Mode::Compositor && dark && !two_tone).then(|| over(root, text))
}

/// The extra opacity over `under` so that the two together are `total` opaque.
fn over(under: f32, total: f32) -> f32 {
    if under >= 1.0 {
        0.0
    } else {
        (1.0 - (1.0 - total) / (1.0 - under)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_names() {
        let cases = [
            (Some("baked"), Mode::Baked),
            (Some(" Compositor"), Mode::Compositor),
            (Some("blur"), Mode::Compositor),
            (Some("off"), Mode::Off),
            (Some("0.9"), Mode::Off),
            (None, Mode::Off),
        ];
        for (v, want) in cases {
            assert_eq!(parse(v), want, "{v:?}");
        }
    }

    #[test]
    fn reads_the_glass_table_only() {
        let toml = "theme = \"auto\"\nmode = \"baked\"\n[glass]\nmode = \"compositor\" # his\n[tmux]\nmode = \"x\"\n";
        assert_eq!(glass_key(toml, "mode").as_deref(), Some("compositor"));
        assert_eq!(glass_key("[tmux]\nmode = 1\n", "mode"), None);
    }

    #[test]
    fn no_glass_in_light() {
        for mode in [Mode::Off, Mode::Baked, Mode::Compositor] {
            assert_eq!(shown_of(mode, false), Mode::Off);
            assert_eq!(shown_of(mode, true), mode);
        }
    }

    #[test]
    fn sheets_reach_the_text_opacity() {
        let a = over(ROOT_ALPHA, TEXT_ALPHA);
        assert!((1.0 - (1.0 - ROOT_ALPHA) * (1.0 - a) - TEXT_ALPHA).abs() < 1e-5);
        assert_eq!(over(1.0, 0.86), 0.0);
    }

    #[test]
    fn only_a_one_tone_dark_sheet_is_see_through() {
        let t = Some(over(ROOT_ALPHA, TEXT_ALPHA));
        let cases = [
            (Mode::Compositor, false, true, t),
            (Mode::Compositor, true, true, None),
            (Mode::Compositor, false, false, None),
            (Mode::Baked, false, true, None),
            (Mode::Off, false, true, None),
        ];
        for (mode, two, dark, want) in cases {
            let got = sheet_alpha(mode, two, dark, ROOT_ALPHA, TEXT_ALPHA);
            assert_eq!(got, want, "{mode:?} two-tone {two} dark {dark}");
        }
    }
}
