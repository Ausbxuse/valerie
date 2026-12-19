//! The network's readings for the corner and its card (iter-864's procnet): each interface's
//! bytes from `/proc/net/dev`, the rates between two samples (the physical interfaces summed and
//! each by name, the tailnet apart), the bytes since boot, and the card's rate words.

/// One `/proc/net/dev` line: the interface, its received and sent bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IfBytes {
    pub name: String,
    pub rx: u64,
    pub tx: u64,
}

pub fn parse(text: &str) -> Vec<IfBytes> {
    text.lines()
        .filter_map(|l| {
            let (name, rest) = l.split_once(':')?;
            let f: Vec<u64> = rest
                .split_whitespace()
                .filter_map(|x| x.parse().ok())
                .collect();
            Some(IfBytes {
                name: name.trim().to_string(),
                rx: *f.first()?,
                tx: *f.get(8)?,
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Loopback, containers' and bridges': not counted.
    Skip,
    Physical,
    /// The tailnet's, whose bytes a physical one carries already.
    Tailscale,
}

fn kind(name: &str) -> Kind {
    const SKIP: [&str; 4] = ["docker", "veth", "virbr", "br-"];
    if name == "lo" || SKIP.iter().any(|p| name.starts_with(p)) {
        Kind::Skip
    } else if name.starts_with("tailscale") {
        Kind::Tailscale
    } else {
        Kind::Physical
    }
}

/// Bytes per second, down and up.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rate {
    pub rx: f64,
    pub tx: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetRates {
    /// The physical interfaces summed.
    pub total: Rate,
    pub tailscale: Option<Rate>,
    /// Each physical interface, by name.
    pub ifaces: Vec<(String, Rate)>,
    /// The physical interfaces' bytes since boot (the counters as read).
    pub boot: Rate,
}

/// The rates between two samples `secs` apart (an interface new in `cur`, or a counter that went
/// back, counts 0).
pub fn rates(prev: &[IfBytes], cur: &[IfBytes], secs: f64) -> NetRates {
    let mut out = NetRates::default();
    if secs <= 0.0 {
        return out;
    }
    for c in cur {
        let k = kind(&c.name);
        if k == Kind::Skip {
            continue;
        }
        if k == Kind::Physical {
            out.boot.rx += c.rx as f64;
            out.boot.tx += c.tx as f64;
        }
        let Some(p) = prev.iter().find(|p| p.name == c.name) else {
            continue;
        };
        let r = Rate {
            rx: c.rx.saturating_sub(p.rx) as f64 / secs,
            tx: c.tx.saturating_sub(p.tx) as f64 / secs,
        };
        if k == Kind::Tailscale {
            let t = out.tailscale.get_or_insert_with(Rate::default);
            t.rx += r.rx;
            t.tx += r.tx;
        } else {
            out.total.rx += r.rx;
            out.total.tx += r.tx;
            out.ifaces.push((c.name.clone(), r));
        }
    }
    out
}

/// A card's rate: "1.2 MB/s", "340 KB/s", "0 B/s" (decimal units).
pub fn rate(bytes_per_sec: f64) -> String {
    let b = bytes_per_sec.max(0.0);
    if b < 1000.0 {
        format!("{} B/s", b.round() as u64)
    } else if b < 1e6 {
        format!("{} KB/s", (b / 1e3).round() as u64)
    } else if b < 1e9 {
        format!("{:.1} MB/s", b / 1e6)
    } else {
        format!("{:.1} GB/s", b / 1e9)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_by_interface() {
        let a = "    lo: 999 1 0 0 0 0 0 0 999 1 0 0 0 0 0 0\n  wlan0: 100 2 0 0 0 0 0 0 40 3 0 0 0 0 0 0\ntailscale0: 90 2 0 0 0 0 0 0 30 3 0 0 0 0 0 0\n";
        let b = "    lo: 5999 1 0 0 0 0 0 0 5999 1 0 0 0 0 0 0\n  wlan0: 2100 2 0 0 0 0 0 0 1040 3 0 0 0 0 0 0\ntailscale0: 490 2 0 0 0 0 0 0 30 3 0 0 0 0 0 0\n  docker0: 9 0 0 0 0 0 0 0 9 0 0 0 0 0 0 0\n";
        let r = rates(&parse(a), &parse(b), 2.0);
        assert_eq!(
            r.total,
            Rate {
                rx: 1000.0,
                tx: 500.0
            }
        );
        assert_eq!(r.ifaces.len(), 1, "loopback and containers left out");
        assert_eq!(r.ifaces[0].0, "wlan0");
        assert_eq!(r.tailscale, Some(Rate { rx: 200.0, tx: 0.0 }));
        assert_eq!(
            r.boot,
            Rate {
                rx: 2100.0,
                tx: 1040.0
            }
        );
        let words = [0.0, 340.0, 17e3, 1.2e6, 3.4e9].map(rate);
        assert_eq!(
            words,
            ["0 B/s", "340 B/s", "17 KB/s", "1.2 MB/s", "3.4 GB/s"]
        );
    }
}
