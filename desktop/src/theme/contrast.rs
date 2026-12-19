//! WCAG contrast: how far a colour stands off the ground it is drawn on (the palettes' test).

use gpui::{Hsla, Rgba};

use super::{Theme, hex};

/// The least contrast of words (secondary text), and of icons, marks and faint text.
const TEXT: f32 = 4.5;
const ICON: f32 = 3.0;

fn luminance(c: Rgba) -> f32 {
    let f = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
}

/// `top` as it shows over the opaque `under` (sRGB mix, as the renderer blends).
fn over(top: Hsla, under: Hsla) -> Hsla {
    let (t, u) = (top.to_rgb(), under.to_rgb());
    let mix = |t: f32, u: f32| t * top.a + u * (1.0 - top.a);
    Hsla::from(Rgba {
        r: mix(t.r, u.r),
        g: mix(t.g, u.g),
        b: mix(t.b, u.b),
        a: 1.0,
    })
}

/// WCAG contrast (1 to 21) of `ink`, blended if translucent, on the opaque `ground`.
fn ratio(ink: Hsla, ground: Hsla) -> f32 {
    let (a, b) = (
        luminance(over(ink, ground).to_rgb()),
        luminance(ground.to_rgb()),
    );
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// A colour as `0xRRGGBB`.
fn bits(c: Hsla) -> u32 {
    let c = c.to_rgb();
    let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    (b(c.r) << 16) | (b(c.g) << 8) | b(c.b)
}

#[path = "contrast_tests.rs"]
mod tests;
