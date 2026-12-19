//! A video's playback without I/O: playing or paused, where, how fast and how loud. Keys turn
//! into what to do (decode from a time, stop, one still frame, tell mpv); `pace` times each frame
//! against the clock.

use std::time::Duration;

use super::keys::Cmd;
use super::video::fmt_time;

/// `<` and `>` step through these (past 2× the frames can't keep up at full size).
const SPEEDS: [f64; 6] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
/// mpv's volume range: 100 is unchanged.
const VOLUME_MAX: f64 = 130.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Volume {
    pub level: f64,
    pub muted: bool,
}

impl Volume {
    /// A step un-mutes, as in most players.
    fn step(self, d: f64) -> Volume {
        let level = (self.level + d).clamp(0.0, VOLUME_MAX).round();
        Volume {
            level,
            muted: false,
        }
    }
}

/// What playback asks of the decoder and mpv.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// (Re)start the frames and the sound at this time.
    Play(f64),
    /// Stop the frames (ffmpeg ends) and pause the sound.
    Stop,
    /// One frame at this time, while paused.
    Still(f64),
    Volume(Volume),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Playback {
    pub pos: f64,
    pub playing: bool,
    pub speed: f64,
    pub volume: Volume,
    duration: f64,
}

impl Playback {
    /// Paused at the start.
    pub fn new(duration: f64) -> Playback {
        Playback {
            pos: 0.0,
            playing: false,
            speed: 1.0,
            volume: Volume {
                level: 100.0,
                muted: false,
            },
            duration,
        }
    }

    pub fn apply(&mut self, cmd: &Cmd) -> Vec<Do> {
        match *cmd {
            Cmd::PlayPause if self.playing => {
                self.playing = false;
                vec![Do::Stop]
            }
            Cmd::PlayPause => {
                if self.pos >= self.duration - 0.05 {
                    self.pos = 0.0;
                }
                self.playing = true;
                vec![Do::Play(self.pos)]
            }
            Cmd::Seek(d) => self.seek(self.pos + d),
            Cmd::SeekStart => self.seek(0.0),
            Cmd::Speed(n) => {
                let i = SPEEDS.iter().position(|s| *s == self.speed).unwrap_or(2) as i32;
                self.speed = SPEEDS[(i + n).clamp(0, SPEEDS.len() as i32 - 1) as usize];
                self.restart()
            }
            Cmd::Volume(d) => {
                self.volume = self.volume.step(d);
                vec![Do::Volume(self.volume)]
            }
            Cmd::Mute => {
                self.volume.muted = !self.volume.muted;
                vec![Do::Volume(self.volume)]
            }
            _ => Vec::new(),
        }
    }

    /// The frames ran out: paused at the end; the next play starts over.
    pub fn ended(&mut self) -> Vec<Do> {
        self.playing = false;
        self.pos = self.duration;
        vec![Do::Stop]
    }

    /// The view changed size: frames at the new size from where it is.
    pub fn restart(&self) -> Vec<Do> {
        if self.playing {
            vec![Do::Play(self.pos)]
        } else {
            vec![Do::Still(self.pos)]
        }
    }

    /// `0:12 / 1:03`, the speed and volume when not as usual.
    pub fn label(&self) -> String {
        let mut s = format!("{} / {}", fmt_time(self.pos), fmt_time(self.duration));
        if self.speed != 1.0 {
            s += &format!(" · {}×", self.speed);
        }
        if self.volume.muted {
            s += " · muted";
        } else if self.volume.level != 100.0 {
            s += &format!(" · vol {:.0}%", self.volume.level);
        }
        s
    }

    fn seek(&mut self, t: f64) -> Vec<Do> {
        self.pos = t.clamp(0.0, (self.duration - 0.1).max(0.0));
        self.restart()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    /// Early: look again after this long (at most a quarter second).
    Wait(Duration),
    Show,
    /// Late by more than a frame, and a newer one is waiting.
    Drop,
}

/// What to do with the frame of time `pts` when the clock reads `clock`.
pub fn pace(pts: f64, clock: f64, period: f64, newer_waiting: bool) -> Pace {
    let ahead = pts - clock;
    if ahead > 0.002 {
        Pace::Wait(Duration::from_secs_f64(ahead.min(0.25)))
    } else if -ahead > period && newer_waiting {
        Pace::Drop
    } else {
        Pace::Show
    }
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;
