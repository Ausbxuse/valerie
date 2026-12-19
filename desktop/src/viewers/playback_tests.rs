//! Tests of `playback`: keys to decoder and mpv work, the end, the label, frame pacing.

use std::time::Duration;

use super::{Do, Pace, Playback, Volume, pace};
use crate::viewers::keys::Cmd;

#[test]
fn keys_play_pause_and_seek() {
    let mut p = Playback::new(60.0);
    // (command, what to do, pos, playing)
    let check: &[(Cmd, &[Do], f64, bool)] = &[
        (Cmd::Seek(5.0), &[Do::Still(5.0)], 5.0, false),
        (Cmd::PlayPause, &[Do::Play(5.0)], 5.0, true),
        (Cmd::Seek(-60.0), &[Do::Play(0.0)], 0.0, true),
        (Cmd::Seek(600.0), &[Do::Play(59.9)], 59.9, true),
        (Cmd::PlayPause, &[Do::Stop], 59.9, false),
        (Cmd::PlayPause, &[Do::Play(59.9)], 59.9, true),
        (Cmd::Speed(1), &[Do::Play(59.9)], 59.9, true),
        (Cmd::SeekStart, &[Do::Play(0.0)], 0.0, true),
        (Cmd::Zoom(2.0), &[], 0.0, true),
    ];
    for (cmd, want, pos, playing) in check {
        assert_eq!(p.apply(cmd), *want, "{cmd:?}");
        assert!(
            (p.pos - pos).abs() < 1e-9 && p.playing == *playing,
            "{cmd:?}: {p:?}"
        );
    }
    assert_eq!(p.speed, 1.25);
    assert_eq!(p.ended(), [Do::Stop]);
    assert_eq!(
        p.apply(&Cmd::PlayPause),
        [Do::Play(0.0)],
        "the end starts over"
    );
}

#[test]
fn speed_volume_and_label() {
    let mut p = Playback::new(63.0);
    for _ in 0..9 {
        p.apply(&Cmd::Speed(1));
    }
    assert_eq!(p.speed, 2.0, "the ladder's top");
    p.apply(&Cmd::Speed(-8));
    assert_eq!(p.speed, 0.5);
    let loud = Volume {
        level: 130.0,
        muted: false,
    };
    assert_eq!(p.apply(&Cmd::Volume(500.0)), [Do::Volume(loud)]);
    p.apply(&Cmd::Mute);
    assert!(p.volume.muted);
    p.apply(&Cmd::Volume(-30.0));
    assert_eq!(
        p.volume,
        Volume {
            level: 100.0,
            muted: false
        },
        "a step un-mutes"
    );
    p.pos = 12.0;
    assert_eq!(p.label(), "0:12 / 1:03 · 0.5×");
    p.apply(&Cmd::Mute);
    assert_eq!(p.label(), "0:12 / 1:03 · 0.5× · muted");
}

#[test]
fn frames_wait_show_or_drop() {
    let period = 1.0 / 30.0;
    assert_eq!(
        pace(2.0, 1.875, period, false),
        Pace::Wait(Duration::from_millis(125))
    );
    assert_eq!(
        pace(5.0, 1.0, period, false),
        Pace::Wait(Duration::from_millis(250))
    );
    assert_eq!(pace(1.0, 1.001, period, true), Pace::Show);
    assert_eq!(
        pace(1.0, 1.1, period, false),
        Pace::Show,
        "late, but nothing newer"
    );
    assert_eq!(pace(1.0, 1.1, period, true), Pace::Drop);
}
