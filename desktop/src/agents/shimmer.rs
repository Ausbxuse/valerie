//! The live line's shimmer, as iter-864: the word "Working" in the quiet colour with a band of
//! the text colour sweeping through it every 1.8 s (a cosine band 0.3 of the word wide), redrawn
//! on the marks' clock (`motion::mark_clock`) while it is drawn; nothing ticks otherwise.
//! The agent column's header sweeps its working time the same way.

use std::time::Duration;

use gpui::{AnyElement, Div, HighlightStyle, Hsla, Rgba, StyledText, div, prelude::*};

use crate::theme::Theme;

/// One sweep of the band through the word (iter-864's `SHIMMER_PERIOD_S`).
pub const PERIOD: Duration = Duration::from_millis(1800);
/// The band's half width, as a share of the word (`SHIMMER_HALF`).
const HALF: f32 = 0.3;
/// The word that shimmers.
const WORD: &str = "Working";

/// How much of the band's colour lies at `u` (0 the word's left, 1 its right) at phase `t`
/// (0…1 of a sweep): the band enters from the left and leaves at the right (iter-864's
/// `shimmer_gain`).
pub fn gain(u: f32, t: f32) -> f32 {
    let x = t.rem_euclid(1.0);
    let centre = -HALF + x * (1.0 + 2.0 * HALF);
    let d = ((u - centre) / HALF).clamp(-1.0, 1.0);
    0.5 + 0.5 * (d * std::f32::consts::PI).cos()
}

/// `a` towards `b` by `k`, in RGB.
fn mix(a: Hsla, b: Hsla, k: f32) -> Hsla {
    let (a, b) = (Rgba::from(a), Rgba::from(b));
    let l = |x: f32, y: f32| x + (y - x) * k;
    Rgba {
        r: l(a.r, b.r),
        g: l(a.g, b.g),
        b: l(a.b, b.b),
        a: l(a.a, b.a),
    }
    .into()
}

/// The live line ("Working · 3m · 4.2k tok"): "Working" shimmers, the rest stands still; a
/// view of its own on the marks' clock (`mover::mover`), so a frame of it draws only the line.
pub fn line(words: &str, theme: &Theme) -> AnyElement {
    let (words, theme) = (words.to_string(), theme.clone());
    let draw = move || {
        let sheen = sheen(&words, WORD.len(), theme.thought, theme.text);
        super::live::quiet(swept(sheen), &theme)
    };
    crate::mover::mover("working", draw).into_any_element()
}

/// `sheen` drawn again on the marks' next tick (`motion::mark_clock`).
pub fn swept(sheen: StyledText) -> Div {
    let clock = crate::motion::mark_clock().absolute().size_0();
    div().relative().child(sheen).child(clock)
}

/// `words` with a band of `band` sweeping through its first `n` bytes over `muted` (the header's
/// working time, in the working colour, sweeps whole).
pub fn sheen(words: &str, n: usize, muted: Hsla, band: Hsla) -> StyledText {
    let words: gpui::SharedString = words.to_string().into();
    let n = n.min(words.len());
    // a step of the band per tick of the marks' clock
    let steps = (PERIOD.as_secs_f32() / crate::motion::MARK_FRAME.as_secs_f32()).round();
    let t = crate::motion::phase(std::time::Instant::now(), PERIOD);
    let t = (t * steps).floor() / steps;
    let marks: Vec<_> = (0..n)
        .filter(|&i| words.is_char_boundary(i))
        .map(|i| {
            let end = (i + 1..=n)
                .find(|&e| words.is_char_boundary(e))
                .unwrap_or(n);
            let u = (i as f32 + 0.5) / n as f32;
            (i..end, HighlightStyle::color(mix(muted, band, gain(u, t))))
        })
        .collect();
    StyledText::new(words).with_highlights(marks)
}

#[cfg(test)]
mod tests {
    use super::gain;

    #[test]
    fn the_band_sweeps_left_to_right_once_per_period() {
        // at the start and the end of a sweep the band is off the word: none of its colour
        for u in [0.0, 0.5, 1.0] {
            assert!(gain(u, 0.0) < 1e-4 && gain(u, 0.999) < 1e-2, "{u}");
        }
        // half way the band's peak sits on the word's middle, its tails short of the edges
        assert!((gain(0.5, 0.5) - 1.0).abs() < 1e-4);
        assert!(gain(0.0, 0.5) < 1e-4 && gain(1.0, 0.5) < 1e-4);
        // it moves right: the left of the word lights before its right
        let peak = |t: f32| {
            (0..=20).max_by(|&a, &b| gain(a as f32 / 20.0, t).total_cmp(&gain(b as f32 / 20.0, t)))
        };
        assert!(peak(0.3) < peak(0.5) && peak(0.5) < peak(0.7));
        assert_eq!(
            gain(0.4, 0.25),
            gain(0.4, 1.25),
            "a pure function of the phase"
        );
    }
}
