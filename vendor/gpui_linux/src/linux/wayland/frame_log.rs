//! `VALERIE_FRAME_LOG=1` (stderr, which is valerie.log when started from the desktop) or
//! `=/a/file`: one line per stretch of presented frames, at most 2 s each and ended when the
//! window has nothing more to draw: presents a second, the intervals between them, the main
//! thread's CPU time per frame and the wheel events that came; and, where the compositor says
//! when each frame reached the screen (wp_presentation), how many came a refresh later than the
//! stretch's quickest and how many vblanks went by without a new frame. Off: nothing is measured.

use std::io::Write as _;
use std::time::{Duration, Instant};

const STRETCH: Duration = Duration::from_secs(2);
/// Intervals counted by length: a refresh of a 240 Hz panel, two, up to four, more.
const REFRESH_MS: f32 = 1000.0 / 240.0;

#[derive(Default)]
pub(super) struct FrameLog {
    /// When each present started.
    presents: Vec<Instant>,
    /// The main thread's CPU per frame, ms: views rendered, laid out and painted.
    build: Vec<f32>,
    /// And the scene encoded, submitted and presented.
    draw: Vec<f32>,
    wheel: u32,
    unfocused: u32,
    /// The thread's CPU clock when the frame began.
    began: Duration,
    /// Wall time, ms: views drawn, and the present (waits included).
    build_wall: Vec<f32>,
    draw_wall: Vec<f32>,
    began_at: Option<Instant>,
    /// Between frames: wall ms from one present's end to the next frame, and the CPU spent then.
    gap_wall: Vec<f32>,
    gap_cpu: Vec<f32>,
    ended: Option<(Instant, Duration)>,
    /// When each committed frame began (monotonic ns), until the compositor says it was shown;
    /// kept across stretches.
    waiting: std::collections::VecDeque<u64>,
    began_ns: u64,
    /// Each shown frame's time from its start to the screen, ms; the refresh, ms.
    latency: Vec<f32>,
    refresh: f32,
    /// Vblanks between consecutive shown frames that showed none; frames dropped unseen.
    skipped: u64,
    last_seq: Option<u64>,
    dropped: u32,
    views: super::frame_views::StretchViews,
    /// Stretches of one or two frames (a terminal's line, a clock's tick), summed.
    short: super::frame_views::Short,
}

impl FrameLog {
    pub(super) fn from_env() -> Option<Self> {
        target().map(|_| {
            super::frame_views::StretchViews::start();
            Self::default()
        })
    }

    pub(super) fn wheel(&mut self) {
        self.wheel += 1;
    }

    pub(super) fn begin(&mut self) {
        self.began_ns = mono_ns();
        self.began = cpu_now();
        self.began_at = Some(Instant::now());
        if let Some((at, cpu)) = self.ended.take() {
            self.gap_wall.push(ms(at.elapsed()));
            self.gap_cpu.push(ms(self.began.saturating_sub(cpu)));
        }
    }

    /// The views are drawn into a scene: its present starts.
    pub(super) fn present(&mut self, active: bool) {
        let cpu = cpu_now();
        let now = Instant::now();
        self.presents.push(now);
        let wall = self.began_at.map_or(0.0, |t| ms(now - t));
        self.build_wall.push(wall);
        self.began_at = Some(now);
        self.build.push(ms(cpu.saturating_sub(self.began)));
        self.unfocused += u32::from(!active);
        self.began = cpu;
        self.views.frame(wall);
    }

    pub(super) fn presented(&mut self) {
        self.draw.push(ms(cpu_now().saturating_sub(self.began)));
        let wall = self.began_at.map_or(0.0, |t| ms(t.elapsed()));
        self.draw_wall.push(wall);
        self.ended = Some((Instant::now(), cpu_now()));
        if self.presents[0].elapsed() >= STRETCH {
            self.flush();
        }
    }

    /// The frame just drawn is committed with a request to hear when it is shown.
    pub(super) fn committed(&mut self) {
        self.waiting.push_back(self.began_ns);
    }

    /// The compositor showed the oldest committed frame at (ns, refresh ns, vblank), or dropped it.
    pub(super) fn shown(&mut self, at: Option<(u64, u32, u64)>) {
        let Some(began) = self.waiting.pop_front() else {
            return;
        };
        let Some((ns, refresh, seq)) = at else {
            self.dropped += 1;
            return;
        };
        self.latency.push(ns.saturating_sub(began) as f32 / 1e6);
        self.refresh = refresh as f32 / 1e6;
        if let Some(last) = self.last_seq {
            self.skipped += seq.saturating_sub(last + 1);
        }
        self.last_seq = Some(seq);
    }

    /// Writes the stretch (if it had motion) and starts a new one.
    pub(super) fn flush(&mut self) {
        let waiting = std::mem::take(&mut self.waiting);
        let short = std::mem::take(&mut self.short);
        let mut done = std::mem::replace(
            self,
            Self {
                waiting,
                short,
                ..Self::default()
            },
        );
        if done.presents.len() < 3 {
            let views = std::mem::take(&mut done.views);
            if let Some(line) = self.short.add(done.presents.len(), &done.build, views) {
                write(&line);
            }
            return;
        }
        write(&format!("frames: {}\n", done.line()));
    }

    fn line(&self) -> String {
        let mut iv: Vec<f32> = self.presents.windows(2).map(|w| ms(w[1] - w[0])).collect();
        let span = ms(self.presents[self.presents.len() - 1] - self.presents[0]);
        let late = |lo: f32, hi: f32| {
            let n = |v: &&f32| **v >= lo * REFRESH_MS && **v < hi * REFRESH_MS;
            iv.iter().filter(n).count()
        };
        let by_len = [(0.0, 1.5), (1.5, 2.5), (2.5, 4.5), (4.5, f32::MAX)].map(|(a, b)| late(a, b));
        let mut cpu: Vec<f32> = self
            .build
            .iter()
            .zip(&self.draw)
            .map(|(a, b)| a + b)
            .collect();
        format!(
            "{:.0} fps ({} in {span:.0} ms), interval ms {}, refreshes 1/2/3-4/5+: {by_len:?}; cpu ms {} (views {}, present {}); wall views {}, present {}; between frames wall {} cpu {}; {} wheel events, {} unfocused",
            iv.len() as f32 * 1000.0 / span,
            self.presents.len(),
            spread(&mut iv),
            spread(&mut cpu),
            spread(&mut self.build.clone()),
            spread(&mut self.draw.clone()),
            spread(&mut self.build_wall.clone()),
            spread(&mut self.draw_wall.clone()),
            spread(&mut self.gap_wall.clone()),
            spread(&mut self.gap_cpu.clone()),
            self.wheel,
            self.unfocused,
        ) + &self.screen()
            + &self.views.line()
    }

    /// `; on screen: …` when the compositor said when frames were shown.
    fn screen(&self) -> String {
        if self.latency.is_empty() {
            return String::new();
        }
        // A compositor that knows no refresh (a headless one says 0) tells no lateness either.
        let quickest = self.latency.iter().copied().fold(f32::MAX, f32::min);
        let late = self.latency.iter().filter(|l| **l - quickest > 0.5 * self.refresh);
        let late = if self.refresh > 0.0 { late.count() } else { 0 };
        format!(
            "; on screen {} (to the screen ms {}), a refresh late {late}, vblanks skipped {}, dropped {}",
            self.latency.len(),
            spread(&mut self.latency.clone()),
            self.skipped,
            self.dropped,
        )
    }
}

/// One line to the log's target.
fn write(line: &str) {
    match target().as_deref() {
        Some("1") | None => eprint!("{line}"),
        Some(path) => {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path);
            let _ = file.and_then(|mut f| f.write_all(line.as_bytes()));
        }
    }
}

/// `p50/p95/max`.
pub(super) fn spread(v: &mut [f32]) -> String {
    v.sort_by(f32::total_cmp);
    let at = |p: f32| v.get(((v.len().saturating_sub(1)) as f32 * p).round() as usize);
    let [a, b, c] = [0.5, 0.95, 1.0].map(|p| at(p).copied().unwrap_or(0.0));
    format!("{a:.1}/{b:.1}/{c:.1}")
}

fn ms(d: Duration) -> f32 {
    d.as_secs_f32() * 1000.0
}

/// `VALERIE_FRAME_LOG`, else `~/.local/state/valerie/frame-log` when that file exists (read when
/// the app starts, or restarts into a new build): the log then goes to `frames.log` beside it, so
/// a running app is measured in the user's own session without a new launch.
fn target() -> Option<String> {
    if let Ok(v) = std::env::var("VALERIE_FRAME_LOG") {
        return (!v.is_empty() && v != "0").then_some(v);
    }
    let dir = std::path::Path::new(&std::env::var_os("HOME")?).join(".local/state/valerie");
    dir.join("frame-log")
        .exists()
        .then(|| dir.join("frames.log").display().to_string())
}

/// The monotonic clock in ns, the one wp_presentation reports in.
fn mono_ns() -> u64 {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the clock writes one timespec, which `t` is.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
}

/// This thread's CPU time: what a frame costs, whatever it waited for.
fn cpu_now() -> Duration {
    let mut t = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the clock writes one timespec, which `t` is.
    unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_says_its_rate_and_the_refreshes_it_missed() {
        let t = Instant::now();
        let at = |us: u64| t + Duration::from_micros(us);
        let log = FrameLog {
            // three frames a refresh apart, then one a refresh late
            presents: vec![at(0), at(4167), at(8333), at(16667)],
            build: vec![1.0, 2.0, 1.0, 1.0],
            draw: vec![0.5; 4],
            wheel: 4,
            ..Default::default()
        };
        let line = log.line();
        assert!(line.starts_with("180 fps (4 in 17 ms), interval ms 4.2/8.3/8.3, refreshes 1/2/3-4/5+: [2, 1, 0, 0]; cpu ms 1.5/2.5/2.5"), "{line}");
        assert!(line.ends_with("; 4 wheel events, 0 unfocused"), "{line}");
    }

    #[test]
    fn the_screen_says_a_frame_shown_a_refresh_late_and_the_vblanks_without_one() {
        let mut log = FrameLog::default();
        // begun at 0, 4.2, 8.3, 12.5 ms; shown at the next vblank, but the third a vblank later
        // (none new on vblank 3), the fourth dropped unseen
        let refresh = 4_166_667;
        for (began, shown) in [(0, Some(1)), (1, Some(2)), (2, Some(4)), (3, None)] {
            log.began_ns = began * refresh;
            log.committed();
            log.shown(shown.map(|v: u64| (v * refresh + 100_000, refresh as u32, v)));
        }
        let screen = log.screen();
        assert_eq!(
            screen,
            "; on screen 3 (to the screen ms 4.3/8.4/8.4), a refresh late 1, vblanks skipped 1, dropped 1"
        );
    }
}
