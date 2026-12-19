//! The agent column's swap between the thread and the agent's terminal (Alt-s): a 140 ms
//! crossfade with an 8 px slide, as iter-864. Pure: time in, the two views' looks out.

use std::time::Duration;

/// The swap's crossfade (the slide rides it).
pub const FLIP: Duration = Duration::from_millis(140);
/// How far each view slides (px): the leaving one up, the coming one up into place.
pub const SLIDE: f32 = 8.0;

/// cubic-bezier(.2, .8, .2, 1), the mockup's ease-out.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let bez = |a: f32, b: f32, s: f32| {
        3.0 * a * s * (1.0 - s) * (1.0 - s) + 3.0 * b * s * s * (1.0 - s) + s * s * s
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(0.2, 0.2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(0.8, 1.0, (lo + hi) / 2.0)
}

/// The views' looks `t` into the swap (0 at the key, 1 done): (thread opacity, thread y,
/// terminal opacity, terminal y), towards the terminal when `to_term`.
pub fn looks(t: f32, to_term: bool) -> (f32, f32, f32, f32) {
    let e = ease(t);
    let (out_a, out_y, in_a, in_y) = (1.0 - e, -SLIDE * e, e, SLIDE * (1.0 - e));
    if to_term {
        (out_a, out_y, in_a, in_y)
    } else {
        (in_a, in_y, out_a, out_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> bool {
        let d = [a.0 - b.0, a.1 - b.1, a.2 - b.2, a.3 - b.3];
        d.iter().all(|x| x.abs() < 1e-3)
    }

    #[test]
    fn crossfades_and_slides_8px() {
        assert!(near(looks(0.0, true), (1.0, 0.0, 0.0, SLIDE)), "at the key");
        assert!(
            near(looks(1.0, true), (0.0, -SLIDE, 1.0, 0.0)),
            "the terminal in place"
        );
        assert!(
            near(looks(1.0, false), (1.0, 0.0, 0.0, -SLIDE)),
            "back: mirrored"
        );
        assert!(ease(0.5) > 0.5, "an ease-out");
        assert_eq!(FLIP, Duration::from_millis(140));
    }
}
