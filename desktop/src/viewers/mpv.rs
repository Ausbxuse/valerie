//! A video's sound: an mpv that only plays audio (`mpv --no-video --pause
//! --input-ipc-client=fd://0`), driven over its JSON IPC on a socketpair handed to it as stdin.
//! mpv is the clock the frames follow: it reports `time-pos` while playing, a reader thread keeps
//! the latest with the instant it came. mpv quits when the connection closes, so dropping
//! [`Mpv`] or the app ending ends it.

use std::io::{BufRead, BufReader, Write};
use std::os::{fd::OwnedFd, unix::net::UnixStream};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{Value, json};

use super::playback::Volume;
use super::tools;

const TIME_POS_ID: u64 = 1;

#[derive(Clone, Debug, PartialEq)]
enum Event {
    TimePos(f64),
    /// Playback (re)started after a load or a seek.
    Restart,
    Other,
}

fn parse_event(line: &str) -> Event {
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return Event::Other;
    };
    match v.get("event").and_then(Value::as_str) {
        Some("property-change") if v.get("id").and_then(Value::as_u64) == Some(TIME_POS_ID) => v
            .get("data")
            .and_then(Value::as_f64)
            .map_or(Event::Other, Event::TimePos),
        Some("playback-restart") => Event::Restart,
        _ => Event::Other,
    }
}

/// mpv's position as of an instant, run on between its reports.
#[derive(Debug, Default)]
struct ClockState {
    base: Option<(f64, Instant)>,
    seen: Option<f64>,
    playing: bool,
    /// A seek is under way: reports are stale until mpv's `playback-restart`.
    seeking: bool,
    dead: bool,
}

impl ClockState {
    fn on_event(&mut self, ev: &Event, now: Instant) {
        match *ev {
            Event::TimePos(t) => {
                self.seen = Some(t);
                if !self.seeking {
                    self.base = Some((t, now));
                }
            }
            Event::Restart => {
                self.seeking = false;
                self.base = self.seen.map(|t| (t, now));
            }
            Event::Other => {}
        }
    }

    /// The position at `now` for a clock running at `rate`; `None` until mpv has (re)started.
    fn now(&self, now: Instant, rate: f64) -> Option<f64> {
        if self.seeking || self.dead {
            return None;
        }
        let (t, at) = self.base?;
        let ran = now.saturating_duration_since(at).as_secs_f64();
        Some(if self.playing { t + rate * ran } else { t })
    }
}

/// The handle the frame loop reads.
#[derive(Clone, Default)]
pub struct Clock(Arc<Mutex<ClockState>>);

impl Clock {
    fn with<R>(&self, f: impl FnOnce(&mut ClockState) -> R) -> R {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }

    pub fn now(&self, rate: f64) -> Option<f64> {
        self.with(|c| c.now(Instant::now(), rate))
    }

    pub fn dead(&self) -> bool {
        self.with(|c| c.dead)
    }
}

/// A running mpv, audio only.
pub struct Mpv {
    child: Child,
    sock: UnixStream,
    pub clock: Clock,
}

impl Mpv {
    /// mpv paused at the start of `path`.
    pub fn spawn(path: &Path, vol: Volume) -> Result<Mpv, String> {
        let (ours, theirs) = UnixStream::pair().map_err(|e| e.to_string())?;
        let mut cmd = Command::new(tools::mpv());
        let child = crate::child::dies_with_app(&mut cmd)
            .args([
                "--no-config",
                "--no-terminal",
                "--no-video",
                "--audio-display=no",
            ])
            .args([
                "--idle=no",
                "--keep-open=always",
                "--pause",
                "--hr-seek=yes",
            ])
            .args(["--input-ipc-client=fd://0", "--audio-client-name=valerie"])
            .arg(format!("--volume={:.0}", vol.level))
            .arg(format!("--mute={}", if vol.muted { "yes" } else { "no" }))
            .arg("--")
            .arg(path)
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("mpv: {e}"))?;
        let clock = Clock::default();
        clock.with(|c| c.seeking = true);
        let reader = ours.try_clone().map_err(|e| e.to_string())?;
        let c = clock.clone();
        let read = move || {
            for line in BufReader::new(reader).lines().map_while(Result::ok) {
                let ev = parse_event(&line);
                c.with(|s| s.on_event(&ev, Instant::now()));
            }
            c.with(|s| s.dead = true);
        };
        let spawned = std::thread::Builder::new()
            .name("mpv ipc".into())
            .spawn(read);
        spawned.map_err(|e| e.to_string())?;
        let mut m = Mpv {
            child,
            sock: ours,
            clock,
        };
        m.send(&[
            json!("observe_property"),
            json!(TIME_POS_ID),
            json!("time-pos"),
        ]);
        Ok(m)
    }

    fn send(&mut self, args: &[Value]) {
        let mut line = json!({ "command": args }).to_string();
        line.push('\n');
        if self.sock.write_all(line.as_bytes()).is_err() {
            self.clock.with(|c| c.dead = true);
        }
    }

    /// Plays from exactly `t` at `speed`.
    pub fn play_from(&mut self, t: f64, speed: f64) {
        self.clock.with(|c| {
            c.seeking = true;
            c.base = None;
            c.playing = true;
        });
        self.send(&[json!("set_property"), json!("speed"), json!(speed)]);
        self.send(&[json!("seek"), json!(t), json!("absolute+exact")]);
        self.send(&[json!("set_property"), json!("pause"), json!(false)]);
    }

    pub fn pause(&mut self) {
        self.send(&[json!("set_property"), json!("pause"), json!(true)]);
        self.clock.with(|c| c.playing = false);
    }

    pub fn set_volume(&mut self, v: Volume) {
        self.send(&[json!("set_property"), json!("volume"), json!(v.level)]);
        self.send(&[json!("set_property"), json!("mute"), json!(v.muted)]);
    }
}

impl Drop for Mpv {
    fn drop(&mut self) {
        // a closed connection makes mpv quit; the kill is for one that hangs
        let _ = self.sock.shutdown(std::net::Shutdown::Both);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::{ClockState, Event, parse_event};
    use std::time::{Duration, Instant};

    #[test]
    fn events() {
        let pos = r#"{"event":"property-change","id":1,"name":"time-pos","data":2.5}"#;
        assert_eq!(parse_event(pos), Event::TimePos(2.5));
        let unset = r#"{"event":"property-change","id":1,"name":"time-pos"}"#;
        assert_eq!(parse_event(unset), Event::Other);
        assert_eq!(
            parse_event(r#"{"event":"playback-restart"}"#),
            Event::Restart
        );
        assert_eq!(
            parse_event(r#"{"request_id":0,"error":"success"}"#),
            Event::Other
        );
        assert_eq!(parse_event("not json"), Event::Other);
    }

    /// The clock against the order mpv sends events in: stale reports before a seek's restart
    /// are ignored, in between reports it runs on at the rate.
    #[test]
    fn clock_follows_mpv() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut c = ClockState {
            seeking: true,
            ..Default::default()
        };
        c.on_event(&Event::TimePos(1.9), at(10));
        assert_eq!(c.now(at(11), 1.0), None, "before the restart");
        c.on_event(&Event::TimePos(1.0), at(12));
        c.on_event(&Event::Restart, at(13));
        assert_eq!(c.now(at(100), 1.0), Some(1.0), "paused: no advance");
        c.playing = true;
        let t = c.now(at(113), 2.0).unwrap();
        assert!((t - 1.2).abs() < 1e-9, "{t}");
        c.on_event(&Event::TimePos(1.5), at(200));
        assert_eq!(c.now(at(200), 1.0), Some(1.5));
        c.dead = true;
        assert_eq!(c.now(at(300), 1.0), None);
    }
}
