//! The dark and light palettes (dist/themes/dark.toml and light.toml) as `Theme` values.

use super::{Shadow, Theme, hex, size};

impl Theme {
    /// dist/themes/dark.toml.
    pub fn dark() -> Self {
        let c = |rgb| hex(rgb, 1.0);
        let (composer_shadow, to_bottom_shadow, lift, bar_card) = dark_layers();
        Theme {
            dark: true,
            text: c(0xd2d0d8),
            text_2: c(0x8d8a99),
            text_3: c(0x706d7a),
            bg: c(0x151419),
            backdrop: c(0x0f0e12),
            bg_2: c(0x1e1d23),
            line: c(0x2a2930),
            accent: c(0xe9e7ef),
            green: c(0x68c88d),
            blue: c(0x7db2ff),
            purple: c(0xd2a8ff),
            yellow: c(0xe6b450),
            red: c(0xff8a80),
            bar_frame: c(0x1e1d23),
            bar_fg: c(0xd2d0d8),
            bar_muted: c(0x8d8a99),
            bar_card,
            edge: hex(0xffffff, 0.09),
            mark_work: c(0x7db2ff),
            mark_need: c(0xe6b450),
            mark_fail: c(0xff8a80),
            mark_done: c(0x68c88d),
            mark_idle: c(0x8d8a99),
            page: c(0x151419),
            thought: c(0x8d8a99),
            bubble: c(0x2a2930),
            bubble_fg: c(0xd2d0d8),
            code_span: c(0x2a2930),
            code_bg: c(0x24232a),
            code_ring: hex(0xffffff, 0.05),
            rule: c(0x2a2930),
            composer: c(0x24232a),
            composer_ring: hex(0xffffff, 0.10),
            composer_shadow,
            send_bg: c(0xe9e7ef),
            send_fg: c(0x151419),
            send_empty: 0.36,
            hover: hex(0xffffff, 0.15),
            to_bottom_bg: c(0x24232a),
            to_bottom_ring: hex(0xffffff, 0.15),
            to_bottom_shadow,
            sel: hex(0xffffff, 0.24),
            diff_add: hex(0x3a9b64, 0.16),
            diff_del: hex(0xff2740, 0.11),
            lift,
            capsule: hex(0xffffff, 0.07),
            capsule_tint: 0.15,
            quiet: 0.66,
            pick_sheet: hex(0x151419, 0.97),
            pick_sel: c(0x303030),
            pick_chip: (0.13, 0.26),
            set_sheet: c(0x161616),
            set_pane: c(0x191919),
            set_lift: [shadow(0x000000, 0.5, 30.0, 70.0, -15.0)],
        }
    }

    /// iter-864's original light theme (valerie-old 8625748ce^, dist/themes/light.toml): neutral
    /// greys on #fcfcfc sheets, a near-black bubble, colour only for state. Every value is its own.
    pub fn light() -> Self {
        let c = |rgb| hex(rgb, 1.0);
        let (composer_shadow, to_bottom_shadow, lift, bar_card) = light_layers();
        Theme {
            dark: false,
            text: c(0x171717),
            text_2: c(0x575757),
            text_3: c(0x8a8a8a),
            bg: c(0xfcfcfc),
            backdrop: c(0xe8e8eb),
            bg_2: c(0xf4f4f5),
            line: c(0xe4e4e7),
            accent: c(0x18181b),
            green: c(0x2f7a4e),
            blue: c(0x2f65a7),
            purple: c(0x7550a8),
            yellow: c(0x9a6512),
            red: c(0xbf3b3b),
            bar_frame: c(0xf1f1f3),
            bar_fg: c(0x222226),
            bar_muted: c(0x575757),
            bar_card,
            edge: hex(0x000000, 0.09),
            mark_work: c(0x2a6e99),
            mark_need: c(0x9a7408),
            mark_fail: c(0xb03e45),
            mark_done: c(0x2e7d4f),
            mark_idle: c(0x64646a),
            page: c(0xfcfcfc),
            thought: c(0x8a8a8a),
            bubble: c(0x0d0d0d),
            bubble_fg: c(0xf5f5f5),
            code_span: c(0xececec),
            code_bg: c(0xf3f3f3),
            code_ring: hex(0x000000, 0.05),
            rule: hex(0x000000, 0.15),
            composer: c(0xffffff),
            composer_ring: hex(0x000000, 0.0),
            composer_shadow,
            send_bg: c(0x000000),
            send_fg: c(0xffffff),
            send_empty: 0.3,
            hover: hex(0x000000, 0.07),
            to_bottom_bg: c(0xfcfcfc),
            to_bottom_ring: hex(0x000000, 0.10),
            to_bottom_shadow,
            sel: hex(0x000000, 0.12),
            diff_add: hex(0x3a9b64, 0.12),
            diff_del: hex(0xd81e34, 0.08),
            lift,
            capsule: hex(0x000000, 0.055),
            capsule_tint: 0.11,
            quiet: 0.55,
            pick_sheet: c(0xfcfcfc),
            pick_sel: hex(0xc8c8cc, 0.55),
            pick_chip: (0.13, 0.26),
            set_sheet: c(0xffffff),
            set_pane: c(0xfafafa),
            set_lift: [shadow(0x000000, 0.5, 30.0, 70.0, -15.0)],
        }
    }
}

/// A theme's layered looks: the composer's, the to-bottom button's and a lift's shadows, and the
/// bars' card.
type Layers = (
    [Shadow; 2],
    [Shadow; 2],
    [Shadow; 3],
    (gpui::Hsla, [Shadow; 3]),
);

/// The bars' card (dist/themes `[bar] card`, `ring`, `drop`; iter-864 `pill::card`): the ring a
/// hairline, the drops 1 (at least a px) and 2 down, blurred 1.5 and 6.
fn card(
    fill: gpui::Hsla,
    (ring, ring_a): (u32, f32),
    (drop, [a1, a2]): (u32, [f32; 2]),
) -> (gpui::Hsla, [Shadow; 3]) {
    let hair = size::HAIRLINE / size::cp(1.0);
    let drops = [
        shadow(drop, a1, hair.max(1.0), 1.5, 0.0),
        shadow(drop, a2, 2.0, 6.0, 0.0),
    ];
    let ring = shadow(ring, ring_a, 0.0, 0.0, hair);
    (fill, [ring, drops[0], drops[1]])
}

fn shadow(rgb: u32, alpha: f32, y: f32, blur: f32, spread: f32) -> Shadow {
    Shadow {
        colour: hex(rgb, alpha),
        y,
        blur,
        spread,
    }
}

/// The dark theme's composer, to-bottom and lift shadows, and the bars' card.
/// A lift's wide layer falls only down (spread = -2 blur, y = 2 blur): sideways it would tint the
/// gap beside the rail, where the stage cuts it off in a hard edge.
fn dark_layers() -> Layers {
    (
        [
            shadow(0x000000, 0.30, 1.0, 4.0, 0.0),
            shadow(0x000000, 0.38, 6.0, 20.0, 0.0),
        ],
        [
            shadow(0x000000, 0.40, 2.0, 8.0, 0.0),
            shadow(0x000000, 0.30, 4.0, 16.0, 0.0),
        ],
        [
            shadow(0xffffff, 0.05, 0.0, 0.0, 1.25),
            shadow(0x000000, 0.50, 1.25, 2.5, 0.0),
            shadow(0x000000, 0.70, 20.0, 10.0, -20.0),
        ],
        card(
            hex(0xe9e7ef, 0.14),
            (0xffffff, 0.08),
            (0x000000, [0.22, 0.10]),
        ),
    )
}

/// The light theme's composer, to-bottom and lift shadows, and the bars' card. The composer's as ChatGPT's: no line,
/// a 1 px blurred edge at 62 % and a short drop (`0 4px 4px #0000000a, 0 0 1px #0000009e`).
fn light_layers() -> Layers {
    (
        [
            shadow(0x000000, 0.04, 4.0, 4.0, 0.0),
            shadow(0x000000, 0.62, 0.0, 1.0, 0.0),
        ],
        [
            shadow(0x000000, 0.08, 2.0, 8.0, 0.0),
            shadow(0x000000, 0.05, 4.0, 16.0, 0.0),
        ],
        [
            shadow(0x000000, 0.05, 0.0, 0.0, 1.25),
            shadow(0x000000, 0.05, 1.25, 2.5, 0.0),
            shadow(0x000000, 0.18, 15.0, 7.5, -15.0),
        ],
        card(
            hex(0xfcfcfc, 1.0),
            (0x4a4a50, 0.18),
            (0x4a4a50, [0.07, 0.04]),
        ),
    )
}
