//! The shared clipboard slot (`routes::CLIP`): text copied on one device, pasted on another
//! within [`TTL_S`] seconds. The event (`routes::CLIP_STREAM`) says who set it and when, never what.

use serde::{Deserialize, Serialize};

/// The most text the slot holds, in bytes.
pub const MAX: usize = 64 << 10;
/// Seconds a clip is kept.
pub const TTL_S: u64 = 120;

/// `POST /clip`: what was copied; 200 `{"ok":true}`, 413 when longer than [`MAX`].
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct NewClip {
    pub text: String,
}

/// `GET /clip` (404 when there is none, or it is older than [`TTL_S`]).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Clip {
    pub text: String,
    /// The device that copied it ("desk", "fold8").
    pub from: String,
    /// When (Unix ms).
    pub at: u64,
    /// Seconds since.
    pub age: f64,
}

/// A new clip was set (`Event::Clip`): by whom and when, not the text.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct ClipSet {
    pub from: String,
    pub at: u64,
}
