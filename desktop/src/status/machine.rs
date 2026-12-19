//! This machine's vital signs for the corner, read as iter-864 read them (sysfs and procfs only,
//! nothing that wakes the NVIDIA card): the CPU's busy percent between two `/proc/stat` samples,
//! the package temperature from hwmon, memory, network throughput, and the battery with its draw;
//! and, for the tooltip cards, the further readings of [`Detail`].

use std::path::{Path, PathBuf};
use std::time::Instant;

use super::detail::{self, Detail};
use super::net::{self, IfBytes};
use super::procs;

/// What the battery is doing; "Full" and "Not charging" are on mains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Discharging,
    Charging,
    Mains,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub pct: u8,
    pub power: Power,
    /// The draw (or the charge rate), W.
    pub watts: Option<f32>,
}

impl Battery {
    /// Low: under 10 % unless charging (red, and it never leaves a narrow corner).
    pub fn low(&self) -> bool {
        self.power != Power::Charging && self.pct < 10
    }
}

/// The corner's readings; `None`: not read yet, or not on this machine.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vitals {
    pub busy: Option<u8>,
    /// The system part of `busy` (system + irq + softirq), never above it.
    pub sys: Option<u8>,
    /// The CPU package, whole °C.
    pub temp: Option<i64>,
    /// Used (total − available) and total, KiB.
    pub mem: Option<(u64, u64)>,
    pub battery: Option<Battery>,
    /// Bytes per second received and sent over the physical interfaces.
    pub net: Option<(u64, u64)>,
}

/// Idle and total jiffies of `/proc/stat`'s `cpu` line (idle includes iowait).
pub fn stat(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let v: Vec<u64> = line
        .split_whitespace()
        .skip(1)
        .filter_map(|x| x.parse().ok())
        .collect();
    (v.len() >= 4).then(|| {
        (
            v[3] + v.get(4).copied().unwrap_or(0),
            v.iter().take(8).sum(),
        )
    })
}

/// The system jiffies of `/proc/stat`'s `cpu` line: system + irq + softirq.
pub fn system(text: &str) -> Option<u64> {
    let line = text.lines().find(|l| l.starts_with("cpu "))?;
    let v: Vec<u64> = (line.split_whitespace().skip(1))
        .filter_map(|x| x.parse().ok())
        .collect();
    let at = |i: usize| v.get(i).copied().unwrap_or(0);
    (v.len() >= 4).then(|| at(2) + at(5) + at(6))
}

/// The system percent between two samples' system jiffies over the total's change, at most
/// `busy`.
fn sys_pct(prev: (u64, u64), cur: (u64, u64), busy: u8) -> Option<u8> {
    let dt = cur.1.checked_sub(prev.1).filter(|d| *d > 0)?;
    let ds = cur.0.saturating_sub(prev.0);
    Some(((100.0 * ds as f64 / dt as f64).round() as u8).min(busy))
}

/// The busy percent between two `stat` samples.
pub fn busy(prev: (u64, u64), cur: (u64, u64)) -> Option<u8> {
    let (di, dt) = (cur.0.checked_sub(prev.0)?, cur.1.checked_sub(prev.1)?);
    (dt > 0).then(|| {
        (100.0 * (1.0 - di as f64 / dt as f64))
            .clamp(0.0, 100.0)
            .round() as u8
    })
}

/// MemTotal − MemAvailable and MemTotal of `/proc/meminfo`, KiB.
pub fn memory(text: &str) -> Option<(u64, u64)> {
    let field = |name: &str| {
        text.lines()
            .find_map(|l| l.strip_prefix(name))
            .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
    };
    let total = field("MemTotal:").filter(|t| *t > 0)?;
    Some((total.saturating_sub(field("MemAvailable:")?), total))
}

fn int(p: &Path) -> Option<i64> {
    std::fs::read_to_string(p).ok()?.trim().parse().ok()
}

/// One battery from its sysfs directory: capacity, status, and power_now (µW) or
/// current_now × voltage_now (µA, µV).
pub fn battery(dir: &Path) -> Option<Battery> {
    let pct = int(&dir.join("capacity"))?.clamp(0, 100) as u8;
    let status = std::fs::read_to_string(dir.join("status")).unwrap_or_default();
    let power = match status.trim() {
        "Discharging" => Power::Discharging,
        "Charging" => Power::Charging,
        _ => Power::Mains,
    };
    let at = |n: &str| int(&dir.join(n));
    let uw = at("power_now").or_else(|| Some(at("current_now")? * at("voltage_now")? / 1_000_000));
    let read = uw.filter(|w| *w > 0).map(|w| w as f32 / 1e6);
    Some(Battery {
        pct,
        power,
        watts: held(power, read),
    })
}

/// The last rate read in the same state: an idle machine's battery reports 0 now and then
/// (current_now between samples), which blanked the corner's watts until the next real reading.
fn held(power: Power, read: Option<f32>) -> Option<f32> {
    static LAST: std::sync::Mutex<Option<(Power, f32)>> = std::sync::Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    match read {
        Some(w) => {
            *last = Some((power, w));
            Some(w)
        }
        None => last
            .filter(|(p, _)| *p == power && power != Power::Mains)
            .map(|(_, w)| w),
    }
}

fn sorted(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    let digits = |p: &PathBuf| {
        let n = p
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let i = n.find(|c: char| c.is_ascii_digit()).unwrap_or(n.len());
        let j = n[i..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(n.len(), |j| i + j);
        (
            n[..i].to_string(),
            n[i..j].parse::<u64>().unwrap_or(0),
            n[j..].to_string(),
        )
    };
    v.sort_by_key(digits);
    v
}

/// The CPU package's `temp*_input` under `hwmon` (the first label "Package id 0", "Tctl" or
/// "Core 0", in that order), else an unlabelled `temp1_input`.
pub fn temp_file(hwmon: &Path) -> Option<PathBuf> {
    let files: Vec<PathBuf> = sorted(hwmon).iter().flat_map(|m| sorted(m)).collect();
    let name = |f: &PathBuf| {
        f.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string()
    };
    for want in ["Package id 0", "Tctl", "Core 0"] {
        let hit = files.iter().find(|f| {
            name(f).ends_with("_label")
                && std::fs::read_to_string(f).is_ok_and(|l| l.trim() == want)
        });
        if let Some(f) = hit {
            return Some(f.with_file_name(name(f).replace("_label", "_input")));
        }
    }
    files
        .into_iter()
        .find(|f| name(f) == "temp1_input" && !f.with_file_name("temp1_label").exists())
}

/// The temperature's colour: 0 ok, 1 warm from 80 °C, 2 hot from 90 °C.
pub fn temp_level(c: i64) -> usize {
    match c {
        90.. => 2,
        80.. => 1,
        _ => 0,
    }
}

/// The temperature shown after a new reading `read` (iter-864's `settle`): a jitter of 1 °C
/// within one colour keeps `shown`, so a machine at rest rolls no digits (each roll ~9 frames).
pub fn settled_temp(shown: Option<i64>, read: Option<i64>) -> Option<i64> {
    match (shown, read) {
        (Some(a), Some(b)) if (a - b).abs() < 2 && temp_level(a) == temp_level(b) => Some(a),
        (_, b) => b,
    }
}

/// The files, found once, and the last samples the rates are measured from.
pub struct Machine {
    temp: Option<PathBuf>,
    battery: Option<PathBuf>,
    /// The last `/proc/stat` sample: idle and total jiffies, then system and total.
    last_stat: Option<((u64, u64), (u64, u64))>,
    last_net: Option<(Instant, Vec<IfBytes>)>,
    procs: procs::Scan,
}

impl Machine {
    pub fn discover() -> Self {
        let supplies = sorted(Path::new("/sys/class/power_supply"));
        let battery = supplies.into_iter().find(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("BAT"))
                && p.join("capacity").exists()
        });
        Machine {
            temp: temp_file(Path::new("/sys/class/hwmon")),
            battery,
            last_stat: None,
            last_net: None,
            procs: procs::Scan::new(Path::new("/proc")),
        }
    }

    /// The CPU and temperature (each fast tick), the network on `net` ticks, memory, the
    /// battery and the top processes on `slow` ones; what isn't read stays as in `prev` and `d`.
    pub fn sample(&mut self, prev: Vitals, d: &mut Detail, net: bool, slow: bool) -> Vitals {
        let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
        let mut v = prev;
        let text = read("/proc/stat");
        let cur = stat(&text)
            .zip(system(&text))
            .map(|(it, s)| (it, (s, it.1)));
        let was = self.last_stat;
        v.busy = was.zip(cur).and_then(|(a, b)| busy(a.0, b.0));
        v.sys = (was.zip(cur).zip(v.busy)).and_then(|((a, b), n)| sys_pct(a.1, b.1, n));
        self.last_stat = cur;
        let read_temp = self.temp.as_deref().and_then(int).map(|m| m / 1000);
        v.temp = settled_temp(prev.temp, read_temp);
        if net {
            let now = (Instant::now(), net::parse(&read("/proc/net/dev")));
            if let Some((at, was)) = self.last_net.replace(now.clone()) {
                let r = net::rates(&was, &now.1, now.0.duration_since(at).as_secs_f64());
                v.net = Some((r.total.rx as u64, r.total.tx as u64));
                d.net = Some(r);
            }
        }
        if slow {
            d.gpu = super::egpu::mode();
            let mi = read("/proc/meminfo");
            v.mem = memory(&mi);
            d.cache_swap = detail::meminfo_extra(&mi);
            v.battery = self.battery.as_deref().and_then(battery);
            let dir = self.battery.as_deref();
            d.bat = dir
                .zip(v.battery)
                .map(|(dir, b)| detail::bat_more(dir, b.power));
            d.procs = Some(self.procs.scan());
        }
        v
    }

    pub fn on_battery(v: &Vitals) -> bool {
        v.battery.is_some_and(|b| b.power == Power::Discharging)
    }
}

#[cfg(test)]
#[path = "machine_tests.rs"]
mod tests;
