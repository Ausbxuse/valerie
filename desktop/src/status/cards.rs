//! What each corner widget's tooltip says (iter-864's statuscard and status tips, pure): the
//! cards of the CPU, memory, network, battery and usage (a title with its key number, then
//! graphs, meters, label / value rows, hairlines, the top processes), and the one-line notes of
//! the agents, the eGPU tag, the context and the clock.

use chrono::Datelike;
use valerie_proto::status::Usage;

use super::detail::Detail;
use super::egpu::Gpu;
use super::format::{gib_tenths, left, tokens};
use super::machine::{Power, Vitals};
use super::net::rate;
use super::procs::TOP;

/// One section of a card.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// The CPU graph: busy and system percents, oldest first.
    Graph(Vec<u8>, Vec<u8>),
    /// A horizontal meter, 0..1.
    Meter(f32),
    /// Label / value rows (labels dim, values mono right-aligned).
    Rows(Vec<(String, String)>),
    /// Process / value rows (names muted, smaller).
    Procs(Vec<(String, String)>),
    /// A hairline.
    Sep,
    /// A usage window: its label, "19% · 2h14", the used fraction.
    Usage {
        label: String,
        value: String,
        frac: f32,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Card {
    pub title: String,
    /// The key number(s), dim, right of the title.
    pub key: String,
    pub blocks: Vec<Block>,
}

fn rows(v: Vec<(&str, String)>) -> Block {
    Block::Rows(v.into_iter().map(|(a, b)| (a.to_string(), b)).collect())
}

/// The top processes after a hairline, when there are any.
fn procs(blocks: &mut Vec<Block>, rows: Vec<(String, String)>) {
    if !rows.is_empty() {
        blocks.push(Block::Sep);
        blocks.push(Block::Procs(rows));
    }
}

/// "2.1 GB", "340 MB" (binary, as the memory's G).
pub fn size(b: u64) -> String {
    let g = b as f64 / (1u64 << 30) as f64;
    if g >= 1.0 {
        format!("{g:.1} GB")
    } else {
        format!("{} MB", (b as f64 / (1u64 << 20) as f64).round() as u64)
    }
}

/// CPU: "11% · 45°", the graph, user / system / package, the top processes.
pub fn cpu_card(v: &Vitals, d: &Detail, busy: &[u8], sys: &[u8]) -> Card {
    let load = v.busy.unwrap_or(0);
    let s = v.sys.unwrap_or(0).min(load);
    let key = match v.temp {
        Some(t) => format!("{load}% · {t}°"),
        None => format!("{load}%"),
    };
    let mut r = vec![
        ("user", format!("{}%", load - s)),
        ("system", format!("{s}%")),
    ];
    r.extend(v.temp.map(|t| ("package", format!("{t} °C"))));
    let mut blocks = Vec::new();
    if busy.len() >= 2 {
        blocks.push(Block::Graph(busy.to_vec(), sys.to_vec()));
    }
    blocks.push(rows(r));
    let top = d.procs.iter().flat_map(|p| &p.cpu).take(TOP);
    procs(
        &mut blocks,
        top.map(|p| (p.name.clone(), format!("{:.1}%", p.pct)))
            .collect(),
    );
    Card {
        title: "CPU".into(),
        key,
        blocks,
    }
}

/// Memory: "9.0 / 30.8 GB", the meter, used / cache / swap, the top processes.
pub fn mem_card(v: &Vitals, d: &Detail) -> Card {
    let mut blocks = Vec::new();
    let mut key = String::new();
    let mut r = Vec::new();
    if let Some((used, total)) = v.mem {
        key = format!("{} / {} GB", gib_tenths(used), gib_tenths(total));
        let pct = (used as f64 * 100.0 / total.max(1) as f64)
            .round()
            .clamp(0.0, 100.0);
        blocks.push(Block::Meter(pct as f32 / 100.0));
        r.push(("used", format!("{} GB", gib_tenths(used))));
    }
    if let Some((cache, st, sf)) = d.cache_swap {
        r.push(("cache", size(cache * 1024)));
        if st > 0 {
            let g = |k: u64| format!("{:.1}", k as f64 / 1_048_576.0);
            r.push((
                "swap",
                format!("{} / {} GB", g(st.saturating_sub(sf)), g(st)),
            ));
        }
    }
    if !r.is_empty() {
        blocks.push(rows(r));
    }
    let top = d.procs.iter().flat_map(|p| &p.mem).take(TOP);
    procs(
        &mut blocks,
        top.map(|p| (p.name.clone(), size(p.rss))).collect(),
    );
    Card {
        title: "Memory".into(),
        key,
        blocks,
    }
}

/// Network: the busiest interface's name, down / up, since boot, the tailnet.
pub fn net_card(d: &Detail) -> Card {
    let mut card = Card {
        title: "Network".into(),
        ..Card::default()
    };
    let Some(n) = &d.net else {
        return card;
    };
    let busiest = n
        .ifaces
        .iter()
        .max_by(|a, b| (a.1.rx + a.1.tx).total_cmp(&(b.1.rx + b.1.tx)));
    card.key = busiest.map(|i| i.0.clone()).unwrap_or_default();
    let gb = |b: f64| format!("{:.1}", b / (1u64 << 30) as f64);
    let mut r = vec![
        ("↓ download", rate(n.total.rx)),
        ("↑ upload", rate(n.total.tx)),
    ];
    if n.boot.rx + n.boot.tx > 0.0 {
        r.push((
            "since boot",
            format!("{} / {} GB", gb(n.boot.rx), gb(n.boot.tx)),
        ));
    }
    card.blocks.push(rows(r));
    if let Some(t) = n.tailscale {
        let both = format!("↓ {} ↑ {}", rate(t.rx), rate(t.tx));
        card.blocks
            .extend([Block::Sep, rows(vec![("tailscale", both)])]);
    }
    card
}

/// Battery: "70% · discharging", time left (or to full), draw, health; the GPU.
pub fn bat_card(v: &Vitals, d: &Detail) -> Card {
    let more = d.bat.clone().unwrap_or_default();
    let key = v.battery.map_or(String::new(), |b| {
        let state = match b.power {
            Power::Charging => "charging",
            Power::Discharging => "discharging",
            Power::Mains if more.full => "full",
            Power::Mains => "not charging",
        };
        format!("{}% · {state}", b.pct)
    });
    let mut r = Vec::new();
    if let Some((b, t)) = v.battery.zip(more.time_left) {
        let name = if b.power == Power::Charging {
            "to full"
        } else {
            "time left"
        };
        r.push((name, t));
    }
    let watts = v.battery.and_then(|b| b.watts).filter(|w| *w >= 0.5);
    r.extend(watts.map(|w| ("draw", format!("{w:.0} W"))));
    r.extend(more.health.map(|h| ("health", format!("{h}%"))));
    let mut blocks = Vec::new();
    if !r.is_empty() {
        blocks.push(rows(r));
    }
    if let Some(g) = d.gpu {
        let state = match g {
            Gpu::Asleep => "RTX 5090 asleep",
            Gpu::Awake => "RTX 5090 awake",
            Gpu::Docked => "docked · RTX 5090",
        };
        if !blocks.is_empty() {
            blocks.push(Block::Sep);
        }
        blocks.push(rows(vec![("GPU", state.into())]));
    }
    Card {
        title: "Battery".into(),
        key,
        blocks,
    }
}

/// Agent usage: the 5-hour and weekly windows as meters, each with its percent and countdown.
pub fn usage_card(u: &Usage, now: i64) -> Card {
    let windows = [("5 h", u.five_hour), ("week", u.week)];
    let blocks = (windows.into_iter())
        .filter_map(|(name, l)| Some((name, l?)))
        .map(|(name, l)| {
            let mut value = format!("{:.0}%", l.used_pct);
            if l.resets_at > 0 {
                value += &format!(" · {}", left(l.resets_at, now));
            }
            let frac = l.used_pct / 100.0;
            let label = format!("Claude · {name}");
            Block::Usage { label, value, frac }
        })
        .collect();
    Card {
        title: "Agent usage".into(),
        key: String::new(),
        blocks,
    }
}

/// "2 working · 1 needs you · 3 done".
pub fn agents_tip(work: usize, need: usize, done: usize) -> String {
    let mut v = Vec::new();
    if work > 0 {
        v.push(format!("{work} working"));
    }
    if need > 0 {
        v.push(format!(
            "{need} need{} you",
            if need == 1 { "s" } else { "" }
        ));
    }
    if done > 0 {
        v.push(format!("{done} done"));
    }
    v.join(" · ")
}

pub fn gpu_tip(g: Gpu) -> String {
    match g {
        Gpu::Asleep => "Intel iGPU · RTX 5090 asleep",
        Gpu::Awake => "RTX 5090 awake",
        Gpu::Docked => "Docked · the RTX 5090 drives the displays",
    }
    .into()
}

/// "614k of 1M tokens in context".
pub fn ctx_tip(used: u64, max: u64) -> String {
    let m = if max >= 1_000_000 {
        format!("{}M", max / 1_000_000)
    } else {
        format!("{}k", max / 1000)
    };
    format!("{} of {m} tokens in context", tokens(used))
}

/// The clock's note: "Monday 16 December · week 51".
pub fn date_tip(d: chrono::NaiveDate) -> String {
    format!("{} · week {}", d.format("%A %-d %B"), d.iso_week().week())
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
