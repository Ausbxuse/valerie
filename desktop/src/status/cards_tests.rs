//! The cards and notes against iter-864's own test fixture (statuscard's `cards_as_in_the_mock`
//! and status's `tooltips`): the same readings give the same rows, words and order.

use super::*;
use crate::status::detail::BatMore;
use crate::status::machine::Battery;
use crate::status::net::{NetRates, Rate};
use crate::status::procs::{Proc, Top};
use valerie_proto::status::Limit;

fn fixture() -> (Vitals, Detail) {
    let p = |name: &str, pct: f32, rss: u64| Proc {
        name: name.into(),
        pct,
        rss,
    };
    let v = Vitals {
        busy: Some(11),
        sys: Some(3),
        temp: Some(45),
        mem: Some((9_437_184, 33_554_432)),
        battery: Some(Battery {
            pct: 70,
            power: Power::Discharging,
            watts: Some(10.2),
        }),
        net: Some((17_000, 44_000)),
    };
    let cpu = ["cargo", "valerie", "gnome-shell", "zed"];
    let cpu = cpu.iter().zip([6.2, 2.1, 1.4, 0.4]);
    let d = Detail {
        cache_swap: Some((8_598_323, 16 * 1_048_576, 16 * 1_048_576 - 104_858)),
        bat: Some(BatMore {
            full: false,
            time_left: Some("3:19".into()),
            health: Some(94),
        }),
        procs: Some(Top {
            cpu: cpu.map(|(n, pct)| p(n, pct, 0)).collect(),
            mem: vec![
                p("valerie", 0.0, 1_503_238_553),
                p("firefox", 0.0, 1_181_116_006),
                p("rust-analyzer", 0.0, 966_367_641),
            ],
        }),
        net: Some(NetRates {
            total: Rate { rx: 17e3, tx: 44e3 },
            tailscale: None,
            ifaces: vec![("wlo1".into(), Rate { rx: 17e3, tx: 44e3 })],
            boot: Rate {
                rx: 2.1 * (1u64 << 30) as f64,
                tx: 0.4 * (1u64 << 30) as f64,
            },
        }),
        gpu: Some(Gpu::Asleep),
    };
    (v, d)
}

fn rows_of(v: &[(&str, &str)]) -> Block {
    Block::Rows(
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
    )
}

fn procs_of(v: &[(&str, &str)]) -> Block {
    Block::Procs(
        v.iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
    )
}

#[test]
fn cards_as_in_the_old_app() {
    let (v, d) = fixture();
    let c = cpu_card(&v, &d, &[10, 11], &[2, 3]);
    assert_eq!((c.title.as_str(), c.key.as_str()), ("CPU", "11% · 45°"));
    assert_eq!(c.blocks[0], Block::Graph(vec![10, 11], vec![2, 3]));
    let user = rows_of(&[("user", "8%"), ("system", "3%"), ("package", "45 °C")]);
    let top = procs_of(&[
        ("cargo", "6.2%"),
        ("valerie", "2.1%"),
        ("gnome-shell", "1.4%"),
    ]);
    assert_eq!(c.blocks[1..], [user, Block::Sep, top]);
    let n = net_card(&d);
    assert_eq!(n.key, "wlo1");
    let net = [
        ("↓ download", "17 KB/s"),
        ("↑ upload", "44 KB/s"),
        ("since boot", "2.1 / 0.4 GB"),
    ];
    assert_eq!(n.blocks, [rows_of(&net)]);
    let m = mem_card(&v, &d);
    assert_eq!(m.key, "9.0 / 32.0 GB");
    assert_eq!(m.blocks[0], Block::Meter(0.28));
    let used = [
        ("used", "9.0 GB"),
        ("cache", "8.2 GB"),
        ("swap", "0.1 / 16.0 GB"),
    ];
    assert_eq!(m.blocks[1], rows_of(&used));
    let top = [
        ("valerie", "1.4 GB"),
        ("firefox", "1.1 GB"),
        ("rust-analyzer", "922 MB"),
    ];
    assert_eq!(m.blocks[3], procs_of(&top));
    let b = bat_card(&v, &d);
    assert_eq!(b.key, "70% · discharging");
    let bat = rows_of(&[("time left", "3:19"), ("draw", "10 W"), ("health", "94%")]);
    let gpu = rows_of(&[("GPU", "RTX 5090 asleep")]);
    assert_eq!(b.blocks, [bat, Block::Sep, gpu]);
    // nothing read yet: a title, no rows
    assert!(net_card(&Detail::default()).blocks.is_empty());
}

#[test]
fn usage_card_and_notes() {
    let u = Usage {
        five_hour: Some(Limit {
            used_pct: 19.0,
            resets_at: 8040,
        }),
        week: Some(Limit {
            used_pct: 23.0,
            resets_at: 0,
        }),
        fetched_at: 0,
    };
    let c = usage_card(&u, 0);
    assert_eq!(c.title, "Agent usage");
    let five = Block::Usage {
        label: "Claude · 5 h".into(),
        value: "19% · 2h14".into(),
        frac: 0.19,
    };
    assert_eq!(c.blocks[0], five);
    assert!(matches!(&c.blocks[1], Block::Usage { label, value, .. }
        if label == "Claude · week" && value == "23%"));
    assert_eq!(agents_tip(2, 2, 0), "2 working · 2 need you");
    assert_eq!(agents_tip(1, 0, 3), "1 working · 3 done");
    assert_eq!(agents_tip(0, 1, 0), "1 needs you");
    assert_eq!(gpu_tip(Gpu::Awake), "RTX 5090 awake");
    assert_eq!(ctx_tip(614_000, 1_000_000), "614k of 1M tokens in context");
    assert_eq!(ctx_tip(122_000, 200_000), "122k of 200k tokens in context");
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 16).unwrap();
    assert_eq!(date_tip(day), "Wednesday 16 December · week 51");
}
