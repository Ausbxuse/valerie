//! The corner cards' further readings (iter-864's `Detail`), beside the bar's own `Vitals`: the
//! page cache and swap, the battery's state word, time left and health, the top processes, the
//! network by interface, and the NVIDIA card's state.

use std::path::Path;

use super::egpu::Gpu;
use super::machine::Power;
use super::net::NetRates;
use super::procs::Top;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    /// Cached, SwapTotal and SwapFree, KiB.
    pub cache_swap: Option<(u64, u64, u64)>,
    pub bat: Option<BatMore>,
    pub procs: Option<Top>,
    pub net: Option<NetRates>,
    pub gpu: Option<Gpu>,
}

/// What the battery's card says beyond the bar's percent and draw.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BatMore {
    /// On mains: "Full" (else "Not charging", held at the charge limit).
    pub full: bool,
    /// "3:19": left on battery, or to full while charging, when the gauge says.
    pub time_left: Option<String>,
    /// Its full charge of its design, percent.
    pub health: Option<u8>,
}

/// Cached, SwapTotal and SwapFree of a `/proc/meminfo` text, KiB.
pub fn meminfo_extra(text: &str) -> Option<(u64, u64, u64)> {
    let (mut c, mut st, mut sf) = (None, None, None);
    for line in text.lines() {
        let mut it = line.split_whitespace();
        match (it.next(), it.next().and_then(|v| v.parse::<u64>().ok())) {
            (Some("Cached:"), Some(v)) => c = Some(v),
            (Some("SwapTotal:"), Some(v)) => st = Some(v),
            (Some("SwapFree:"), Some(v)) => sf = Some(v),
            _ => {}
        }
    }
    Some((c?, st.unwrap_or(0), sf.unwrap_or(0)))
}

fn int(dir: &Path, name: &str) -> Option<i64> {
    std::fs::read_to_string(dir.join(name))
        .ok()?
        .trim()
        .parse()
        .ok()
}

fn hm(min: u64) -> String {
    format!("{}:{:02}", min / 60, min % 60)
}

/// The battery's card readings from its sysfs directory: energy (or charge) over the rate, the
/// time left discharging, to full charging.
pub fn bat_more(dir: &Path, power: Power) -> BatMore {
    let at = |n: &str| int(dir, n);
    let health = (at("energy_full").zip(at("energy_full_design")))
        .or_else(|| at("charge_full").zip(at("charge_full_design")))
        .filter(|(_, design)| *design > 0)
        .map(|(f, d)| (f as f64 * 100.0 / d as f64).round().clamp(0.0, 100.0) as u8);
    let mins = |amount: i64, rate: i64| {
        (rate > 0 && amount > 0).then(|| hm((amount as f64 / rate as f64 * 60.0).round() as u64))
    };
    let time_left = match power {
        Power::Charging => {
            let pair = |f: &str, n: &str, r: &str| Some((at(f)?, at(n)?, at(r)?));
            (pair("energy_full", "energy_now", "power_now"))
                .or_else(|| pair("charge_full", "charge_now", "current_now"))
                .and_then(|(full, now, rate)| mins(full - now, rate))
        }
        Power::Discharging => {
            let v = at("voltage_now");
            let energy = at("energy_now").or_else(|| Some(at("charge_now")? * v? / 1_000_000));
            let rate = at("power_now").or_else(|| Some(at("current_now")? * v? / 1_000_000));
            energy.zip(rate).and_then(|(e, r)| mins(e, r))
        }
        Power::Mains => None,
    };
    let status = std::fs::read_to_string(dir.join("status")).unwrap_or_default();
    BatMore {
        full: status.trim() == "Full",
        time_left,
        health,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_and_memory() {
        let mi = "MemTotal: 32286364 kB\nCached:  8598323 kB\nSwapTotal: 16777216 kB\nSwapFree: 16672358 kB\n";
        assert_eq!(meminfo_extra(mi), Some((8_598_323, 16_777_216, 16_672_358)));
        let d = std::env::temp_dir().join(format!("valerie-bat-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for (f, v) in [
            ("status", "Discharging"),
            ("energy_now", "33200000"),
            ("power_now", "10000000"),
            ("energy_full", "47000000"),
            ("energy_full_design", "50000000"),
        ] {
            std::fs::write(d.join(f), format!("{v}\n")).unwrap();
        }
        let b = bat_more(&d, Power::Discharging);
        assert_eq!(b.time_left.as_deref(), Some("3:19"), "33.2 Wh at 10 W");
        assert_eq!((b.full, b.health), (false, Some(94)));
        let b = bat_more(&d, Power::Charging);
        assert_eq!(
            b.time_left.as_deref(),
            Some("1:23"),
            "13.8 Wh to go at 10 W"
        );
        std::fs::write(d.join("status"), "Full\n").unwrap();
        assert_eq!(bat_more(&d, Power::Mains).time_left, None);
        assert!(bat_more(&d, Power::Mains).full);
        let _ = std::fs::remove_dir_all(&d);
    }
}
