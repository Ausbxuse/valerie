//! The code view's gutter colours and sizes (iter-864's decor `Pal`, zed-editor): neutral chrome, colour only for meaning (git added lake, changed blue-grey, deleted rose; errors, warnings).

#![allow(non_snake_case)] // sizes are functions of the scale, as theme::size's

use super::size::dp;
use super::{Shadow, Theme, hex};
use gpui::Hsla;

/// The gutter left of the code at the UI scale 0.8: code at 44, numbers right-aligned to 28,
/// 3 px git bars at 33.
pub fn GUTTER_W() -> f32 {
    dp(44.0)
}
pub fn NUM_RIGHT() -> f32 {
    dp(28.0)
}
pub fn GIT_X() -> f32 {
    dp(33.0)
}
pub fn GIT_W() -> f32 {
    dp(3.0)
}
/// An error's mark and the gap after it, at the line end.
pub fn SEV_MARK() -> f32 {
    dp(10.0)
}
pub fn SEV_GAP() -> f32 {
    dp(5.0)
}
/// The diagnostic card (iter-864's hover_card): width, type, side padding, corner.
pub fn CARD_W() -> f32 {
    dp(292.0)
}
pub fn CARD_TEXT() -> (f32, f32) {
    let (a, b) = (10.4, 15.0);
    (dp(a), dp(b))
}
pub fn CARD_SMALL() -> f32 {
    dp(9.6)
}
pub fn CARD_PAD_X() -> f32 {
    dp(11.0)
}
pub fn CARD_RADIUS() -> f32 {
    dp(12.0)
}

/// The completion floats (iter-864's compm2 `Geo`, px at 0.8): rows, the menu's gap to the
/// caret line, the detail's room to the right edge, the kind tile's gap to the label, the least
/// gap before the detail, the scroll thumb, the kind icon; the docs panel's width, padding on
/// every side, line, prose type and code type.
#[derive(Clone, Copy, Debug)]
pub struct Cmp {
    pub row: f32,
    pub pad: f32,
    pub end: f32,
    pub gap: f32,
    pub detail_gap: f32,
    pub thumb: f32,
    pub icon: f32,
    pub docs_w: f32,
    pub docs_pad: f32,
    pub docs_line: f32,
    pub docs_prose: f32,
    pub docs_code: f32,
}

pub fn CMP() -> Cmp {
    let whole = |v: f32| dp(v).round();
    Cmp {
        row: whole(22.0),
        pad: whole(3.0),
        end: whole(8.0),
        gap: whole(8.0),
        detail_gap: whole(16.0),
        thumb: whole(3.0),
        icon: dp(12.0),
        docs_w: whole(250.0),
        docs_pad: whole(11.0),
        docs_line: whole(15.0),
        docs_prose: dp(10.4),
        docs_code: super::size::cp(12.0),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Pal {
    pub num: Hsla,
    pub num_cur: Hsla,
    pub band: Hsla,
    pub guide: Hsla,
    pub guide_on: Hsla,
    pub err: Hsla,
    pub warn: Hsla,
    pub info: Hsla,
    pub add: Hsla,
    pub change: Hsla,
    pub del: Hsla,
    pub card: Hsla,
    pub card_edge: Hsla,
    pub card_shadow: Shadow,
    /// The completion floats (iter-864's zed-editor menu): the selected row, the scroll thumb,
    /// their soft lift.
    pub pop_sel: Hsla,
    pub thumb: Hsla,
    pub pop_shadow: Shadow,
}

/// A note's code ink (iter-864's `code_fg`).
pub fn note_code(t: &Theme) -> Hsla {
    hex(if t.dark { 0xe6edf3 } else { 0x1f2328 }, 1.0)
}

impl Pal {
    pub fn of(t: &Theme) -> Pal {
        let ink = if t.dark {
            hex(0xffffff, 1.0)
        } else {
            hex(0, 1.0)
        };
        let a = |dark: f32, light: f32| ink.opacity(if t.dark { dark } else { light });
        let c = |dark: u32, light: u32| hex(if t.dark { dark } else { light }, 1.0);
        Pal {
            num: t.text_3,
            num_cur: c(0xe4e4e7, 0x18181b),
            band: a(0.035, 0.032),
            guide: a(0.065, 0.075),
            guide_on: a(0.17, 0.2),
            err: c(0xe38b96, 0xb03e45),
            warn: c(0xe6c27a, 0x9a7408),
            info: t.text_3,
            add: c(0x8fd3e6, 0x2a6e99),
            change: c(0x9aa3b5, 0x6b7385),
            del: c(0xef7b7b, 0xbf3b3b),
            card: c(0x1c1c1f, 0xffffff),
            card_edge: a(0.09, 0.1),
            card_shadow: Shadow {
                colour: hex(0, if t.dark { 0.55 } else { 0.14 }),
                y: 10.0,
                blur: 30.0,
                spread: 0.0,
            },
            pop_sel: a(0.075, 0.05),
            thumb: a(0.09, 0.09),
            pop_shadow: Shadow {
                colour: hex(0, if t.dark { 0.30 } else { 0.06 }),
                y: 2.0,
                blur: 8.0,
                spread: 0.0,
            },
        }
    }

    /// A diagnostic's colour by severity (1 error, 2 warning, else info).
    pub fn sev(&self, sev: u8) -> Hsla {
        match sev {
            1 => self.err,
            2 => self.warn,
            _ => self.info,
        }
    }
}
