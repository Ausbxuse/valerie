//! The reply `yy` copied flashes, as iter-864's: the selection colour at 35 % opacity fading
//! out over 250 ms on the terminal copy's curve (`term::copied::flash_alpha`); no frames after it.

use std::time::Duration;

use gpui::{Animation, AnimationExt, AnyElement, Div, ElementId, Hsla, IntoElement, Styled};

use crate::term::copied::flash_alpha;

/// How long the wash takes to fade (iter-864's agent `FLASH_MS`).
pub const FLASH: Duration = Duration::from_millis(250);

/// `row` washed for the `n`th yank (a new `n` starts the flash again).
pub fn wash(row: Div, n: u64, sel: Hsla) -> AnyElement {
    row.with_animation(
        ElementId::NamedInteger("yank-flash".into(), n),
        Animation::new(crate::motion::scaled(FLASH)),
        move |d, t| {
            d.bg(Hsla {
                a: flash_alpha(t),
                ..sel
            })
        },
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::flash_alpha;

    #[test]
    fn the_wash_starts_at_35_percent_and_is_gone_at_the_end() {
        let at = |ms: f32| flash_alpha(ms / 250.0);
        assert!((at(0.0) - 0.35).abs() < 1e-6);
        assert!(
            (at(125.0) - 0.35 * 0.75).abs() < 1e-6,
            "quadratic: {}",
            at(125.0)
        );
        assert_eq!(at(250.0), 0.0);
    }
}
