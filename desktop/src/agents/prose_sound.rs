//! The one recording a note plays in place (iter-864's inline audio): a click on its row plays it in mpv (the video viewer's sound player) or pauses it; a click again goes on from there, from the start once it had ended. It stops itself at its end, and when another starts.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{App, EntityId, Window};

use crate::viewers::mpv::Mpv;
use crate::viewers::playback::Volume;

/// How often a playing row's clock is drawn again.
const TICK: Duration = Duration::from_millis(250);

/// iter-864's clock: from where it started, by the wall clock (mpv is only its sound).
struct Playing {
    path: PathBuf,
    _mpv: Mpv,
    from: f64,
    since: Instant,
    /// Its length, when ffprobe gave one.
    dur: Option<f64>,
}

#[derive(Default)]
struct Sound {
    playing: Option<Playing>,
    /// A paused recording and where.
    paused: Option<(PathBuf, f64)>,
    /// A redraw is on its way.
    ticking: bool,
}

thread_local! {
    static SOUND: RefCell<Sound> = RefCell::default();
}

/// What a click on a recording does.
#[derive(Debug, PartialEq)]
enum Step {
    /// The one playing: pause it here.
    Pause(f64),
    /// Play from here.
    Play(f64),
}

/// A click on `path` (`dur` long) with `playing` and `paused` as they are.
fn step(
    path: &Path,
    dur: Option<f64>,
    playing: Option<(&Path, f64)>,
    paused: Option<(&Path, f64)>,
) -> Step {
    if let Some((_, at)) = playing.filter(|(p, _)| *p == path) {
        return Step::Pause(at.max(0.0));
    }
    let from = paused.filter(|(p, _)| *p == path).map_or(0.0, |(_, t)| t);
    match dur.is_some_and(|d| from >= d - 0.25) {
        true => Step::Play(0.0),
        false => Step::Play(from),
    }
}

/// Plays or pauses the recording at `path`.
pub fn toggle(path: &Path, dur: Option<f64>) {
    SOUND.with_borrow_mut(|s| {
        let now = s.playing.as_ref().map(|p| (p.path.as_path(), at(p)));
        let paused = s.paused.as_ref().map(|(p, t)| (p.as_path(), *t));
        match step(path, dur, now, paused) {
            Step::Pause(t) => {
                s.playing = None;
                s.paused = Some((path.to_path_buf(), t));
            }
            Step::Play(from) => {
                (s.playing, s.paused) = (None, None);
                let vol = Volume {
                    level: 100.0,
                    muted: false,
                };
                match Mpv::spawn(path, vol) {
                    Ok(mut mpv) => {
                        mpv.play_from(from, 1.0);
                        s.playing = Some(Playing {
                            path: path.to_path_buf(),
                            _mpv: mpv,
                            from,
                            since: Instant::now(),
                            dur,
                        });
                    }
                    Err(e) => eprintln!("valerie: playing {}: {e}", path.display()),
                }
            }
        }
    });
}

fn at(p: &Playing) -> f64 {
    let t = p.from + p.since.elapsed().as_secs_f64();
    p.dur.map_or(t, |d| t.min(d))
}

/// How far into `path` it is playing; none when it isn't (one that ended is let go).
pub fn at_time(path: &Path) -> Option<f64> {
    SOUND.with_borrow_mut(|s| {
        let p = s.playing.as_ref().filter(|p| p.path == path)?;
        let raw = p.from + p.since.elapsed().as_secs_f64();
        if p.dur.is_some_and(|d| raw > d + 0.3) {
            s.playing = None;
            return None;
        }
        Some(at(p))
    })
}

/// While a recording plays, the view `window` is drawing is drawn again in a moment.
pub fn tick(window: &mut Window, cx: &mut App) {
    let tick =
        SOUND.with_borrow_mut(|s| s.playing.is_some() && !std::mem::replace(&mut s.ticking, true));
    if tick {
        redraw(window.current_view(), window, cx);
    }
}

fn redraw(view: EntityId, window: &mut Window, cx: &mut App) {
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(TICK).await;
            SOUND.with_borrow_mut(|s| s.ticking = false);
            let _ = cx.update(|_, cx| cx.notify(view));
        })
        .detach();
}

#[cfg(test)]
mod tests {
    use super::{Step, step};
    use std::path::Path;

    #[test]
    fn a_click_plays_pauses_and_goes_on() {
        let (a, b) = (Path::new("/n/a.mp3"), Path::new("/n/b.mp3"));
        let dur = Some(90.0);
        assert_eq!(step(a, dur, None, None), Step::Play(0.0));
        assert_eq!(step(a, dur, Some((a, 12.5)), None), Step::Pause(12.5));
        assert_eq!(step(a, dur, None, Some((a, 12.5))), Step::Play(12.5));
        assert_eq!(
            step(a, dur, None, Some((a, 89.9))),
            Step::Play(0.0),
            "ended"
        );
        assert_eq!(
            step(b, dur, Some((a, 3.0)), Some((b, 7.0))),
            Step::Play(7.0)
        );
        assert_eq!(step(b, None, None, Some((a, 7.0))), Step::Play(0.0));
    }
}
