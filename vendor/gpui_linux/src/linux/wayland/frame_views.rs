//! A stretch's views, for the frame log: per view type how many ran their render and the time
//! spent in its own elements per frame, the views notified, and the frames drawn whole
//! (gpui's `views_log`, measured while the log is on).

use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Views named in a line, the costliest first.
const SHOWN: usize = 8;
/// Short stretches are summed this long, then written as one line.
const SHORT_EVERY: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct StretchViews {
    frames: u32,
    /// Per view type: renders, and ms in its own elements, summed over the stretch's frames.
    views: HashMap<&'static str, (u32, f32)>,
    notified: HashMap<&'static str, u32>,
    /// Who asked for the frames, by call site (`asks`).
    asked: HashMap<&'static str, u32>,
    refreshed: u32,
}

impl StretchViews {
    /// Measures the views from now on.
    pub(super) fn start() {
        gpui::views_log::set_on(true);
        crate::asks::start();
    }

    /// Adds the frame just drawn, its views `wall` ms from its start: what no view or step of
    /// the window's draw took (input, the platform's frame) is `(other)`.
    pub(super) fn frame(&mut self, wall: f32) {
        for (site, n) in crate::asks::take() {
            *self.asked.entry(site).or_default() += n;
        }
        let Some(f) = gpui::views_log::take() else {
            return;
        };
        let named: f32 = f.views.values().map(|v| v.0.as_secs_f32() * 1000.0).sum();
        self.views.entry("(other)").or_default().1 += (wall - named).max(0.0);
        self.frames += 1;
        self.refreshed += u32::from(f.refreshed);
        for (name, (time, ran)) in f.views {
            let v = self.views.entry(name).or_default();
            v.0 += ran;
            v.1 += time.as_secs_f32() * 1000.0;
        }
        for (name, n) in f.notified {
            *self.notified.entry(name).or_default() += n;
        }
    }

    fn merge(&mut self, other: StretchViews) {
        self.frames += other.frames;
        self.refreshed += other.refreshed;
        for (name, (ran, ms)) in other.views {
            let v = self.views.entry(name).or_default();
            v.0 += ran;
            v.1 += ms;
        }
        for (name, n) in other.notified {
            *self.notified.entry(name).or_default() += n;
        }
        for (site, n) in other.asked {
            *self.asked.entry(site).or_default() += n;
        }
    }

    /// `; drawn whole N; notified: A 75, …; ran: Shell 75, …; own ms a frame: Shell 2.9, …`.
    pub(super) fn line(&self) -> String {
        if self.frames == 0 {
            return String::new();
        }
        let n = self.frames as f32;
        let notified = top(self.notified.iter().map(|(k, v)| (*k, *v as f32)), |v| {
            format!("{v:.0}")
        });
        let ran = self.views.iter().filter(|(_, v)| v.0 > 0);
        let ran = top(ran.map(|(k, v)| (*k, v.0 as f32)), |v| format!("{v:.0}"));
        let own = top(self.views.iter().map(|(k, v)| (*k, v.1 / n)), |v| {
            format!("{v:.2}")
        });
        let asked = top(self.asked.iter().map(|(k, v)| (*k, *v as f32)), |v| {
            format!("{v:.0}")
        });
        format!(
            "; drawn whole {}; notified: {notified}; asked: {asked}; ran: {ran}; own ms a frame: {own}",
            self.refreshed
        )
    }
}

/// Stretches of one or two frames (a terminal's line, a clock's tick), which a stretch's own
/// line leaves out: summed, a line every `SHORT_EVERY`.
#[derive(Default)]
pub(super) struct Short {
    since: Option<Instant>,
    stretches: u32,
    frames: usize,
    /// Each frame's views, CPU ms.
    build: Vec<f32>,
    views: StretchViews,
}

impl Short {
    /// Adds a short stretch; the summed line when it is due.
    pub(super) fn add(
        &mut self,
        frames: usize,
        build: &[f32],
        views: StretchViews,
    ) -> Option<String> {
        if frames == 0 {
            return None;
        }
        let since = *self.since.get_or_insert_with(Instant::now);
        self.stretches += 1;
        self.frames += frames;
        self.build.extend_from_slice(build);
        self.views.merge(views);
        if since.elapsed() < SHORT_EVERY {
            return None;
        }
        let mut done = std::mem::take(self);
        Some(format!(
            "short: {} frames in {} stretches over {:.1} s, cpu views ms {}{}\n",
            done.frames,
            done.stretches,
            since.elapsed().as_secs_f32(),
            super::frame_log::spread(&mut done.build),
            done.views.line(),
        ))
    }
}

/// The `SHOWN` largest, as `name value, …`.
fn top(items: impl Iterator<Item = (&'static str, f32)>, fmt: impl Fn(f32) -> String) -> String {
    let mut v: Vec<_> = items.collect();
    v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
    let shown: Vec<String> = v
        .iter()
        .take(SHOWN)
        .map(|(k, x)| format!("{k} {}", fmt(*x)))
        .collect();
    match shown.is_empty() {
        true => "none".into(),
        false => shown.join(", "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stretch_names_its_costliest_views() {
        let mut s = StretchViews {
            frames: 2,
            ..Default::default()
        };
        s.views.insert("Shell", (2, 5.0));
        s.views.insert("TermView", (2, 1.0));
        s.views.insert("Part", (0, 0.1));
        s.notified.insert("TermView", 2);
        assert_eq!(
            s.line(),
            "; drawn whole 0; notified: TermView 2; asked: none; ran: Shell 2, TermView 2; own ms a frame: Shell 2.50, TermView 0.50, Part 0.05"
        );
    }
}
