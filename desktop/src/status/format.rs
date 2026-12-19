//! The corner's words (pure): token counts, percents, the time left before a limit resets,
//! rates and sizes in the corner's few figures.

use super::machine::{Battery, Power, Vitals};

/// "614k", "1.2M", "950".
pub fn tokens(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{}k", (n as f64 / 1000.0).round() as u64),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0),
    }
}

/// Percent of `max`, rounded, at most 999.
pub fn pct(used: u64, max: u64) -> u32 {
    ((used as f64 / max.max(1) as f64 * 100.0).round() as u32).min(999)
}

/// The time left until `at` from `now` (seconds since the epoch), four figures at most:
/// "2h10", "45m", "3d4h", "now".
pub fn left(at: i64, now: i64) -> String {
    let mins = ((at - now).max(0) + 59) / 60;
    match mins {
        0 => "now".into(),
        1..60 => format!("{mins}m"),
        60..1440 => format!("{}h{:02}", mins / 60, mins % 60),
        _ => format!("{}d{}h", mins / 1440, mins % 1440 / 60),
    }
}

/// A size or a rate in at most four figures: "4.0K", "871K", "1.2M", "12G", "0B".
pub fn bytes(n: u64) -> String {
    let n = n as f64;
    let (v, unit) = match n {
        n if n >= 1e9 => (n / 1e9, "G"),
        n if n >= 1e6 => (n / 1e6, "M"),
        n if n >= 1e3 => (n / 1e3, "K"),
        n => return format!("{n:.0}B"),
    };
    if v < 10.0 {
        format!("{v:.1}{unit}")
    } else {
        format!("{v:.0}{unit}")
    }
}

/// Used memory in whole GiB, iter-864's label ("10" of 10.19 GiB).
pub fn gib(kib: u64) -> u64 {
    (kib as f64 / 1_048_576.0).round() as u64
}

/// Tenths of a GiB: "9.7".
pub(super) fn gib_tenths(kib: u64) -> String {
    let t = (kib * 10 + 524_288) / 1_048_576;
    format!("{}.{}", t / 10, t % 10)
}

/// The network's module shows from its first rate on, a quiet link's too (as iter-864: coming and
/// going, it slid the modules left of it).
pub fn net_shown(v: &Vitals) -> bool {
    v.net.is_some()
}

/// The plug and "AC": on mains with no draw to show (the mono face's nerd glyph).
pub const PLUGGED: &str = "\u{f1e6}AC";

/// The battery's second line (iter-864's `bat_parts`): the draw "10W" discharging, a bolt and
/// the rate "\u{f0e7}38W" charging, the plug on mains or below half a watt.
pub fn watts(b: &Battery) -> Option<String> {
    let w = b.watts.filter(|w| *w >= 0.5).map(|w| w.min(99.0));
    match (b.power, w) {
        (Power::Discharging, w) => w.map(|w| format!("{w:.0}W")),
        (Power::Charging, Some(w)) => Some(format!("\u{f0e7}{w:.0}W")),
        _ => Some(PLUGGED.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        assert_eq!(tokens(614_000), "614k");
        assert_eq!(tokens(1_200_000), "1.2M");
        assert_eq!(pct(122_000, 200_000), 61);
        assert_eq!(pct(5_000_000, 200_000), 999);
        assert_eq!(left(100 + 130 * 60, 100), "2h10");
        assert_eq!(left(130, 100), "1m");
        assert_eq!(left(50, 100), "now");
        assert_eq!(left(100 + 3 * 86_400 + 4 * 3600, 100), "3d4h");
        for (n, want) in [
            (0, "0B"),
            (4_000, "4.0K"),
            (871_000, "871K"),
            (11_400_000_000, "11G"),
        ] {
            assert_eq!(bytes(n), want);
        }
        assert_eq!(gib(10_187_384), 10);
        assert_eq!(gib_tenths(10_187_384), "9.7");
        let v = Vitals {
            net: Some((500, 0)),
            ..Vitals::default()
        };
        assert!(net_shown(&v), "a quiet link keeps its module");
        assert!(!net_shown(&Vitals::default()), "none before the first rate");
        let bat = |power, watts| Battery {
            pct: 38,
            power,
            watts,
        };
        assert_eq!(
            watts(&bat(Power::Discharging, Some(10.32))).as_deref(),
            Some("10W")
        );
        assert_eq!(
            watts(&bat(Power::Charging, Some(38.4))).as_deref(),
            Some("\u{f0e7}38W")
        );
        assert_eq!(watts(&bat(Power::Charging, None)).as_deref(), Some(PLUGGED));
        assert_eq!(
            watts(&bat(Power::Mains, Some(3.0))).as_deref(),
            Some(PLUGGED)
        );
        assert_eq!(watts(&bat(Power::Discharging, None)), None);
    }
}
