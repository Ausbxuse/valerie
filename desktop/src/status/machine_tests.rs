//! The machine readings against desk's real ones (copied from its /proc and /sys on 12-14),
//! with the numbers iter-864's sysinfo computed from the same files.

use super::*;

fn tree(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("valerie-machine-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for (rel, body) in files {
        let p = d.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, format!("{body}\n")).unwrap();
    }
    d
}

#[test]
fn desk_cpu_and_memory() {
    let a = "cpu  2391682 36338 1170860 75755244 3123515 215754 86170 0 0 0\ncpu0 1 2 3 4\n";
    let b = "cpu  2391755 36338 1170884 75756586 3123693 215758 86172 0 0 0\n";
    // 1520 idle of 1623 jiffies: iter-864's cpu_pct gives 6.35, shown 6
    assert_eq!(busy(stat(a).unwrap(), stat(b).unwrap()), Some(6));
    assert_eq!(
        busy(stat(b).unwrap(), stat(a).unwrap()),
        None,
        "a counter going back"
    );
    let mi = "MemTotal:       32286364 kB\nMemFree: 1 kB\nMemAvailable:   22098980 kB\n";
    assert_eq!(memory(mi), Some((10_187_384, 32_286_364)));
    // system 24, irq 4 and softirq 2 of 1623 jiffies: 1.85, shown 2
    let sys = |t: &str| (system(t).unwrap(), stat(t).unwrap().1);
    assert_eq!(sys_pct(sys(a), sys(b), 6), Some(2));
}

#[test]
fn desk_battery() {
    let d = tree(
        "bat",
        &[
            ("BAT0/capacity", "38"),
            ("BAT0/status", "Discharging"),
            ("BAT0/current_now", "681000"),
            ("BAT0/voltage_now", "15160000"),
        ],
    );
    let b = battery(&d.join("BAT0")).unwrap();
    // iter-864's battery_watts: 681000 µA × 15160000 µV / 1e6 = 10323960 µW
    assert_eq!((b.pct, b.power), (38, Power::Discharging));
    assert!((b.watts.unwrap() - 10.32396).abs() < 1e-4);
    std::fs::write(d.join("BAT0/status"), "Not charging\n").unwrap();
    std::fs::write(d.join("BAT0/current_now"), "0\n").unwrap();
    let b = battery(&d.join("BAT0")).unwrap();
    assert_eq!((b.power, b.watts), (Power::Mains, None));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn package_temperature_file() {
    let d = tree(
        "hwmon",
        &[
            ("hwmon0/temp1_label", "Composite"),
            ("hwmon0/temp1_input", "38850"),
            ("hwmon7/temp2_label", "Core 0"),
            ("hwmon7/temp2_input", "50000"),
            ("hwmon7/temp1_label", "Package id 0"),
            ("hwmon7/temp1_input", "43000"),
        ],
    );
    assert_eq!(temp_file(&d), Some(d.join("hwmon7/temp1_input")));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_temperature_jitter_of_one_degree_is_not_shown() {
    assert_eq!(settled_temp(None, Some(45)), Some(45), "the first reading");
    assert_eq!(settled_temp(Some(45), Some(46)), Some(45));
    assert_eq!(settled_temp(Some(45), Some(44)), Some(45));
    assert_eq!(settled_temp(Some(45), Some(47)), Some(47), "2 °C: moves");
    assert_eq!(
        settled_temp(Some(79), Some(80)),
        Some(80),
        "into another colour"
    );
    assert_eq!(settled_temp(Some(45), None), None);
}
