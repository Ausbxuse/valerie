//! When a waiting update may restart the app: after a quiet moment (no key for [`QUIET`], no
//! draft in a focused composer), or once the user has been away [`AWAY`] whatever is open.

use std::time::Duration;

/// How long no key was pressed before the restart may happen.
pub const QUIET: Duration = Duration::from_secs(2);
/// After this long without a key a focused draft no longer holds the restart back: nobody is
/// typing, and the session keeps the draft.
pub const AWAY: Duration = Duration::from_secs(120);

/// The window at the moment an update looks for a quiet moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moment {
    /// Since the last key.
    pub idle: Duration,
    /// A composer has the keyboard and text in it.
    pub drafting: bool,
}

/// What a waiting update does at a [`Moment`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Restart,
    /// Look again after this long (unless a key comes first).
    After(Duration),
}

pub fn decide(m: Moment) -> Decision {
    let wait = if m.drafting { AWAY } else { QUIET };
    match wait.checked_sub(m.idle) {
        Some(left) if !left.is_zero() => Decision::After(left),
        _ => Decision::Restart,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restarts_only_at_a_quiet_moment() {
        let ms = Duration::from_millis;
        for (idle, drafting, want) in [
            (ms(0), false, Decision::After(QUIET)),
            (ms(1500), false, Decision::After(ms(500))),
            (QUIET, false, Decision::Restart),
            (ms(9000), false, Decision::Restart),
            (QUIET, true, Decision::After(AWAY - QUIET)),
            (AWAY - ms(1), true, Decision::After(ms(1))),
            (AWAY, true, Decision::Restart),
        ] {
            assert_eq!(
                decide(Moment { idle, drafting }),
                want,
                "{idle:?} {drafting}"
            );
        }
    }
}
