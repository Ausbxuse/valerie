//! Which thread row holds an archive search's hit: the first bubble or reply whose words hold the
//! excerpt's own words (its `…` ends cut off).

use crate::agents::steps::{Body, Row};

/// The row of `rows` that `hit` came from; the first row when none says it.
pub fn row_of(rows: &[Row], hit: &str) -> usize {
    let core = hit.trim_matches('…').trim();
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let says = |r: &Row| match &r.body {
        Body::User(t) | Body::Reply(t) => !core.is_empty() && flat(t).contains(core),
        _ => false,
    };
    rows.iter().position(says).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(body: Body) -> Row {
        Row {
            key: String::new(),
            body,
        }
    }

    #[test]
    fn the_hit_lands_on_the_message_that_says_it() {
        let rows = [
            row(Body::User("Make the drawer settle".into())),
            row(Body::Reply(
                "Damping 0.35\nsettles in 12 frames with no overshoot.".into(),
            )),
            row(Body::User("Again: settles in 12 frames".into())),
        ];
        assert_eq!(row_of(&rows, "…0.35 settles in 12 frames…"), 1);
        assert_eq!(row_of(&rows, "Again: settles"), 2);
        assert_eq!(row_of(&rows, "nowhere"), 0);
        assert_eq!(row_of(&rows, "…"), 0);
    }
}
