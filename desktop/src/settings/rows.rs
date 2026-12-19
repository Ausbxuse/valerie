//! The settings on the sheet, as iter-864's table named and described them, grouped by page:
//! only those this app reads (theme, interface size, reduced motion, glass, the browser's, the
//! terminal's long-command mark).

use super::pages::{Control, Group, Setting};

const fn row(
    (table, key, env): (&'static str, &'static str, &'static str),
    (title, desc): (&'static str, &'static str),
    default: &'static str,
    control: Control,
) -> Setting {
    Setting {
        table,
        key,
        env,
        title,
        desc,
        default,
        control,
    }
}

pub const THEME: Setting = row(
    ("", "theme", "VALERIE_THEME"),
    (
        "Theme",
        "auto follows the desktop's light/dark preference; dark is snappy, light is snappy_light.",
    ),
    "auto",
    Control::Choice(&[("auto", "Automatic"), ("dark", "Dark"), ("light", "Light")]),
);

pub const UI_SCALE: Setting = row(
    ("ui", "scale", "VALERIE_UI_SCALE"),
    (
        "Interface size",
        "One knob for every text size and space (0.75-1.5).",
    ),
    "0.8",
    Control::Slider {
        min: 0.75,
        max: 1.5,
    },
);

pub const REDUCED: Setting = row(
    ("", "reduced_motion", "VALERIE_REDUCED_MOTION"),
    (
        "Reduce motion",
        "Columns and pickers snap instead of sliding and fading.",
    ),
    "false",
    Control::Switch,
);

pub const GLASS: Setting = row(
    ("glass", "mode", "VALERIE_GLASS"),
    (
        "Glass effect",
        "Off is flat; Baked frosts the wallpaper; Blur lets the compositor blur what is behind.",
    ),
    "off",
    Control::Choice(&[("off", "Off"), ("baked", "Baked"), ("compositor", "Blur")]),
);

const SEE_THROUGH: &[Setting] = &[
    row(
        ("glass", "window_opacity", "VALERIE_GLASS_WINDOW_OPACITY"),
        (
            "Window opacity",
            "blur mode: how opaque the window is where no text is (margins, gaps between columns).",
        ),
        "0.7",
        Control::Slider { min: 0.0, max: 1.0 },
    ),
    row(
        ("glass", "text_opacity", "VALERIE_GLASS_TEXT_OPACITY"),
        (
            "Under text",
            "blur mode: the least opacity under text (columns, bars), so it stays legible over any window behind.",
        ),
        "0.86",
        Control::Slider { min: 0.0, max: 1.0 },
    ),
];

const BROWSER: &[Setting] = &[
    row(
        ("browser", "zoom", "VALERIE_BROWSER_ZOOM"),
        (
            "Page zoom",
            "Page zoom a browser column starts at (1.0 = 100%, a CSS px per logical px; Ctrl-+ / Ctrl-- / Ctrl-0 per column).",
        ),
        "0.8",
        Control::Slider {
            min: 0.25,
            max: 2.0,
        },
    ),
    row(
        (
            "browser",
            "firefox_import",
            "VALERIE_BROWSER_FIREFOX_IMPORT",
        ),
        (
            "Firefox bookmarks and history",
            "The address bar (o, Ctrl-l) also lists your Firefox bookmarks and history, read from a copy of places.sqlite in your default profile (never written).",
        ),
        "false",
        Control::Switch,
    ),
];

pub(super) const APPEARANCE: &[Group] = &[
    Group {
        title: None,
        desc: None,
        rows: &[THEME, UI_SCALE],
    },
    Group {
        title: Some("Motion"),
        desc: None,
        rows: &[REDUCED],
    },
];

pub(super) const GLASS_PAGE: &[Group] = &[
    Group {
        title: None,
        desc: None,
        rows: &[GLASS],
    },
    Group {
        title: Some("See-through"),
        desc: Some(
            "With the Blur effect: how much of what is behind the window shows. The blur comes from the compositor (GNOME: Blur my Shell).",
        ),
        rows: SEE_THROUGH,
    },
];

pub(super) const BROWSER_PAGE: &[Group] = &[Group {
    title: Some("Browser"),
    desc: None,
    rows: BROWSER,
}];

pub const LONG_COMMAND: Setting = row(
    ("terminal", "long_command", "VALERIE_TERM_LONG_COMMAND"),
    (
        "Long command after",
        "A command that ran this long, finishing in a window you are not on, marks that window in the rail until you visit it, as a bell does (0 = only bells).",
    ),
    "10",
    Control::Seconds {
        max: 3600,
        zero: "only bells",
    },
);

pub(super) const TERMINAL_PAGE: &[Group] = &[Group {
    title: Some("Alerts"),
    desc: Some("Colour only: the window's dot in the rail, until you visit it."),
    rows: &[LONG_COMMAND],
}];
