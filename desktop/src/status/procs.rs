//! The top processes by CPU and by memory for the corner's cards (iter-864's procnet scan): every
//! numeric `/proc/<pid>` (kernel threads skipped), CPU as the change in utime + stime over the
//! time between two scans (per core, as top: one core is 100 %), memory as statm's resident pages.
//! About 400 small reads, so it runs on the slow tick only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// USER_HZ, 100 on every Linux ABI the app runs on.
const CLK_TCK: f64 = 100.0;
const PAGE: u64 = 4096;
/// How many a card lists.
pub const TOP: usize = 3;

/// One card row: the process's name, its CPU percent (CPU rows) and its resident bytes
/// (memory rows).
#[derive(Clone, Debug, PartialEq)]
pub struct Proc {
    pub name: String,
    pub pct: f32,
    pub rss: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Top {
    pub cpu: Vec<Proc>,
    pub mem: Vec<Proc>,
}

/// `/proc/<pid>/stat`'s name, parent and utime + stime ticks (the name may hold spaces and
/// parentheses: it runs to the last `)`).
pub fn stat(text: &str) -> Option<(String, u32, u64)> {
    let (open, close) = (text.find('(')?, text.rfind(')')?);
    let name = text.get(open + 1..close)?.to_string();
    let rest: Vec<&str> = text.get(close + 1..)?.split_whitespace().collect();
    let ppid = rest.get(1)?.parse().ok()?;
    let ticks = rest.get(11)?.parse::<u64>().ok()? + rest.get(12)?.parse::<u64>().ok()?;
    Some((name, ppid, ticks))
}

/// Walks `/proc`, keeping each process's ticks for the next scan's CPU percents.
pub struct Scan {
    root: PathBuf,
    prev: HashMap<u32, u64>,
    at: Option<Instant>,
}

impl Scan {
    pub fn new(root: &Path) -> Self {
        Scan {
            root: root.to_path_buf(),
            prev: HashMap::new(),
            at: None,
        }
    }

    /// One scan; the CPU rows stay empty on the first (nothing to measure from).
    pub fn scan(&mut self) -> Top {
        let now = Instant::now();
        let secs = self.at.map(|a| now.duration_since(a).as_secs_f64());
        let (mut ticks, mut top) = (HashMap::new(), Rows::default());
        let dirs = std::fs::read_dir(&self.root)
            .into_iter()
            .flatten()
            .flatten();
        for e in dirs {
            let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<u32>().ok()) else {
                continue;
            };
            let dir = e.path();
            let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok();
            let Some((name, ppid, t)) = read("stat").as_deref().and_then(stat) else {
                continue;
            };
            // kthreadd and its children
            if pid == 2 || ppid == 2 {
                continue;
            }
            ticks.insert(pid, t);
            let was = self.prev.get(&pid).copied();
            if let Some((secs, was)) = secs.zip(was).filter(|(s, _)| *s > 0.0) {
                let pct = (t.saturating_sub(was) as f64 / (secs * CLK_TCK) * 100.0) as f32;
                if pct > 0.0 {
                    let (name, rss) = (name.clone(), 0);
                    top.cpu.push((pid, Proc { name, pct, rss }));
                }
            }
            let pages =
                read("statm").and_then(|s| s.split_whitespace().nth(1)?.parse::<u64>().ok());
            if let Some(pages) = pages {
                let rss = pages * PAGE;
                top.mem.push((
                    pid,
                    Proc {
                        name,
                        pct: 0.0,
                        rss,
                    },
                ));
            }
        }
        self.prev = ticks;
        self.at = Some(now);
        Top {
            cpu: best(top.cpu, |p| p.pct as f64),
            mem: best(top.mem, |p| p.rss as f64),
        }
    }
}

/// The scan's rows before they are ranked.
#[derive(Default)]
struct Rows {
    cpu: Vec<(u32, Proc)>,
    mem: Vec<(u32, Proc)>,
}

/// The `TOP` highest by `key`, ties by pid.
fn best(mut v: Vec<(u32, Proc)>, key: impl Fn(&Proc) -> f64) -> Vec<Proc> {
    v.sort_by(|a, b| key(&b.1).total_cmp(&key(&a.1)).then(a.0.cmp(&b.0)));
    v.into_iter().take(TOP).map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_proc() {
        let s = "1234 (tmux: server (x)) S 1 1234 1234 0 -1 4194560 1 0 0 0 250 50 0 0 20 0 1 0";
        assert_eq!(stat(s), Some(("tmux: server (x)".into(), 1, 300)));
        let d = std::env::temp_dir().join(format!("valerie-procs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (pid, name, ppid, rss) in [
            (7, "cargo", 1, 300),
            (8, "kworker/0", 2, 0),
            (9, "zed", 1, 100),
        ] {
            std::fs::create_dir_all(d.join(pid.to_string())).unwrap();
            let st = format!("{pid} ({name}) S {ppid} 0 0 0 0 0 0 0 0 0 10 5 0 0");
            std::fs::write(d.join(format!("{pid}/stat")), st).unwrap();
            std::fs::write(d.join(format!("{pid}/statm")), format!("999 {rss} 0")).unwrap();
        }
        let top = Scan::new(&d).scan();
        assert!(top.cpu.is_empty(), "no CPU rows before a second scan");
        let names: Vec<&str> = top.mem.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            ["cargo", "zed"],
            "by resident size, no kernel threads"
        );
        assert_eq!(top.mem[0].rss, 300 * 4096);
        let _ = std::fs::remove_dir_all(&d);
    }
}
