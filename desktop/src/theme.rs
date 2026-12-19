//! The look: the dark and light palettes of the daily app (iter-864's dist/themes) and its
//! on-screen sizes at the UI scale 0.8.

use gpui::{BoxShadow, Hsla, Rgba, Window, WindowAppearance, point, px};

#[cfg(test)]
mod contrast;
pub mod decor;
pub mod overrides;
mod palette;
#[cfg(not(feature = "live"))]
pub mod size;
#[cfg(not(feature = "live"))]
pub mod size_chrome;
#[cfg(not(feature = "live"))]
pub mod size_note;
#[cfg(not(feature = "live"))]
pub mod size_panels;
#[cfg(not(feature = "live"))]
pub mod size_status;
#[cfg(not(feature = "live"))]
pub mod size_tools;
#[cfg(feature = "live")]
include!(concat!(env!("OUT_DIR"), "/sizes.rs"));
pub mod status;

/// A shadow layer in CSS px, scaled when drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub colour: Hsla,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
}

/// Every colour the app paints with. The workspace keys (`bg`, `line`…) frame the sheets;
/// the agent keys (`page`, `bubble`…) paint the conversation.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub text: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    pub bg: Hsla,
    pub backdrop: Hsla,
    pub bg_2: Hsla,
    pub line: Hsla,
    pub accent: Hsla,
    pub green: Hsla,
    pub blue: Hsla,
    /// IMPORTANT callouts' tint.
    pub purple: Hsla,
    pub yellow: Hsla,
    pub red: Hsla,
    pub bar_frame: Hsla,
    pub bar_fg: Hsla,
    pub bar_muted: Hsla,
    /// The bars' raised card (iter-864 `pill::card`, the shown host tab): its fill, then a
    /// hairline ring and two soft drops.
    pub bar_card: (Hsla, [Shadow; 3]),
    /// The hairline under a focused column's header (the status edge).
    pub edge: Hsla,
    pub mark_work: Hsla,
    pub mark_need: Hsla,
    pub mark_fail: Hsla,
    pub mark_done: Hsla,
    pub mark_idle: Hsla,
    pub page: Hsla,
    pub thought: Hsla,
    pub bubble: Hsla,
    pub bubble_fg: Hsla,
    pub code_span: Hsla,
    pub code_bg: Hsla,
    pub code_ring: Hsla,
    pub rule: Hsla,
    pub composer: Hsla,
    pub composer_ring: Hsla,
    pub composer_shadow: [Shadow; 2],
    pub send_bg: Hsla,
    pub send_fg: Hsla,
    /// The send button's opacity while there is nothing to send.
    pub send_empty: f32,
    pub hover: Hsla,
    pub to_bottom_bg: Hsla,
    pub to_bottom_ring: Hsla,
    pub to_bottom_shadow: [Shadow; 2],
    pub sel: Hsla,
    // Agents conversation (agents/): an edit's added and removed lines.
    pub diff_add: Hsla,
    pub diff_del: Hsla,
    // Shell (shell/): the sheets' lift on the backdrop, the bars' capsules.
    pub lift: [Shadow; 3],
    /// A neutral capsule's fill.
    pub capsule: Hsla,
    /// A tinted capsule's fill: its colour at this alpha.
    pub capsule_tint: f32,
    /// What an unfocused column's header keeps of its ink.
    pub quiet: f32,
    // Picker (picker/): the sheet over the window and its selected row.
    pub pick_sheet: Hsla,
    pub pick_sel: Hsla,
    /// A prefix chip's tint: at rest, and the one in use.
    pub pick_chip: (f32, f32),
    // Settings (settings/): iter-864's sheet, its page pane, its drop shadow.
    pub set_sheet: Hsla,
    pub set_pane: Hsla,
    pub set_lift: [Shadow; 1],
}

/// `#rrggbb` at `alpha`.
pub fn hex(rgb: u32, alpha: f32) -> Hsla {
    let channel = |shift: u32| ((rgb >> shift) & 0xff) as f32 / 255.0;
    Hsla::from(Rgba {
        r: channel(16),
        g: channel(8),
        b: channel(0),
        a: alpha,
    })
}

impl Theme {
    /// VALERIE_THEME=dark|light if set, else config.toml's `theme`, else the window's appearance;
    /// the user's colours over it (`overrides`).
    pub fn current(window: &Window) -> Self {
        let mut t = Self::chosen(window);
        overrides::apply(&mut t);
        t
    }

    fn chosen(window: &Window) -> Self {
        match std::env::var("VALERIE_THEME")
            .ok()
            .or_else(crate::config::theme)
            .as_deref()
        {
            Some("dark") => Self::dark(),
            Some("light") => Self::light(),
            _ => match window.appearance() {
                WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
                WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
            },
        }
    }
}

/// Shadow layers at the UI scale, for `.shadow(…)`.
pub fn shadows(layers: &[Shadow]) -> Vec<BoxShadow> {
    layers
        .iter()
        .map(|s| BoxShadow {
            color: s.colour,
            offset: point(px(0.0), px(size::cp(s.y))),
            blur_radius: px(size::cp(s.blur)),
            spread_radius: px(size::cp(s.spread)),
        })
        .collect()
}

// Terminal column (term/): iter-864's terminal palette, the user's Ghostty themes (`snappy`,
// `snappy_light`). Default text, ground and cursor are the theme's `text`, `page`, `accent` but
// for light's text and ground (`TERM_LIGHT_FG`, `TERM_LIGHT_BG`).

/// The 16 ANSI colours and the selection, as `0xRRGGBB`.
pub struct TermColours {
    pub ansi: [u32; 16],
    pub selection: u32,
    pub selection_fg: u32,
    /// What faint (SGR 2) text keeps of its colour.
    pub dim: f32,
}

pub const TERM_DARK: TermColours = TermColours {
    ansi: [
        0x3a3d4d, 0xe38b96, 0xa3c88b, 0xe6c27a, 0x77bdfb, 0xa890d3, 0x8fd3e6, 0xa9b1d6, //
        0x565f89, 0xec9aa4, 0xb5d6a0, 0xedd096, 0x93cbfc, 0xb4befe, 0xa8def0, 0xe6e4f0,
    ],
    selection: 0x3a3842,
    selection_fg: 0xe6e4f0,
    dim: 0.6,
};

/// Light's default text, and the ground inverse video and the letter under the caret take (the
/// sheet shows through a default cell).
pub const TERM_LIGHT_FG: u32 = 0x222226;
pub const TERM_LIGHT_BG: u32 = 0xffffff;

pub const TERM_LIGHT: TermColours = TermColours {
    ansi: [
        0x3a3a3f, 0xb03e45, 0x36703a, 0x7e5f0e, 0x2a6e99, 0x8a4f8e, 0x1b726c, 0x6b6b70, //
        0x86868b, 0xb84b52, 0x448246, 0x937112, 0x3779a3, 0x965c9a, 0x25857f, 0x1c1c20,
    ],
    selection: 0xd4d4d8,
    selection_fg: 0x222226,
    dim: 0.6,
};
