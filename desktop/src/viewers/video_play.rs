//! A playing video's frame loop: each frame ffmpeg decodes waits until it is due by mpv's clock
//! (the wall clock without sound, or when mpv doesn't start), is dropped when late, and is shown.

use std::time::{Duration, Instant};

use gpui::{AsyncApp, BackgroundExecutor, WeakEntity};

use super::ffmpeg::Frames;
use super::mpv::Clock;
use super::playback::{Pace, pace};
use super::video_view::VideoView;

/// How long a starting or seeking mpv may hold the pictures before the wall clock takes over.
const AUDIO_GRACE: Duration = Duration::from_millis(1500);

/// Times frames by mpv's clock, else by the wall clock from the first frame on.
pub struct Pacer {
    clock: Option<Clock>,
    wall: Option<(f64, Instant)>,
    began: Instant,
    speed: f64,
    period: f64,
    timers: BackgroundExecutor,
}

impl Pacer {
    pub fn new(clock: Option<Clock>, speed: f64, fps: f64, timers: BackgroundExecutor) -> Pacer {
        Pacer {
            clock,
            wall: None,
            began: Instant::now(),
            speed,
            period: 1.0 / fps,
            timers,
        }
    }

    /// Waits until the frame of time `t` is due; false when it is late and a newer one waits.
    async fn due(&mut self, t: f64, first: bool, newer: bool) -> bool {
        loop {
            let now = Instant::now();
            let audio = match (&self.clock, self.wall) {
                (Some(c), None) => match c.now(self.speed) {
                    Some(a) => Some(a),
                    None if first => return true,
                    None if !c.dead() && now - self.began < AUDIO_GRACE => {
                        self.timers.timer(Duration::from_millis(5)).await;
                        continue;
                    }
                    None => None,
                },
                _ => None,
            };
            let clock = audio.unwrap_or_else(|| {
                let (t0, at) = *self.wall.get_or_insert((t, now));
                t0 + self.speed * (now - at).as_secs_f64()
            });
            match pace(t, clock, self.period, newer) {
                Pace::Wait(d) => self.timers.timer(d.div_f64(self.speed)).await,
                Pace::Drop => return false,
                Pace::Show => return true,
            }
        }
    }
}

/// Shows `frames` (from `start` on, `fps` a second) as they fall due, then says the video ended.
pub async fn show_frames(
    this: WeakEntity<VideoView>,
    cx: &mut AsyncApp,
    frames: Frames,
    mut pacer: Pacer,
    start: f64,
    fps: f64,
    size: (u32, u32),
) {
    let mut k = 0u64;
    while let Ok(buf) = frames.rx.recv().await {
        let t = start + k as f64 / fps;
        k += 1;
        if !pacer.due(t, k == 1, !frames.rx.is_empty()).await {
            continue;
        }
        if this.update(cx, |v, cx| v.show(buf, size, t, cx)).is_err() {
            return;
        }
    }
    let _ = this.update(cx, |v, cx| v.ended(cx));
}
