//! The pipe protocol between valerie and `valerie-browser` (the CEF host process): its commands,
//! events and frames, as JSON lines (serde_json) in framing of our own.
//!
//! valerie runs Chromium (CEF, off-screen rendering) in a child process,
//! `valerie-browser`, so the 500 MB engine is loaded only when a browser column
//! opens, a renderer crash cannot take the editor down, and valerie itself does
//! not link libcef (it starts, and says why, without it).
//!
//! The pipe: valerie writes [`Cmd`]s to the child's stdin, one JSON object per
//! line. The child writes [`Event`]s to its stdout the same way; a
//! [`Event::Frame`] line is followed by BGRA (the page as CEF painted it,
//! premultiplied, device pixels): `w * h * 4` bytes, or only the rows of its `rect`. Frames are latest-wins
//! on the child's side: when valerie reads slowly, older frames are dropped, never
//! queued, so a busy UI thread cannot back the browser up.

use serde::{Deserialize, Serialize};

/// One browser (one column) inside the host.
pub type Id = u32;

/// Key event kinds, as CEF takes them (`cef_key_event_type_t`).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KeyKind {
    /// A key went down (no character).
    Down,
    Up,
    /// The character a key typed.
    Char,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// valerie → host.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "c", rename_all = "snake_case")]
pub enum Cmd {
    /// Make a browser of `w`×`h` logical px at `scale` showing `url`.
    Open {
        id: Id,
        url: String,
        w: u32,
        h: u32,
        scale: f32,
    },
    Resize {
        id: Id,
        w: u32,
        h: u32,
        scale: f32,
    },
    Navigate {
        id: Id,
        url: String,
    },
    Back {
        id: Id,
    },
    Forward {
        id: Id,
    },
    Reload {
        id: Id,
    },
    Stop {
        id: Id,
    },
    Close {
        id: Id,
    },
    /// Keyboard focus (the caret blinks only in a focused browser).
    Focus {
        id: Id,
        on: bool,
    },
    /// A hidden browser paints nothing (0 frames off-screen).
    Hidden {
        id: Id,
        hidden: bool,
    },
    /// The most frames a second CEF paints for this browser (its windowless
    /// frame rate): full speed in the focused column, a trickle in a visible
    /// but unfocused one, so an animating page off to the side costs little.
    Rate {
        id: Id,
        fps: u32,
    },
    /// `code` is the Windows virtual-key code ([`vk`]); `ch` the UTF-16 unit
    /// for `Char`; `mods` CEF's `EVENTFLAG_*` bits ([`mods`]).
    Key {
        id: Id,
        kind: KeyKind,
        code: i32,
        ch: u16,
        mods: u32,
    },
    /// Pointer at logical (`x`, `y`) in the view. `button` None = a move.
    Mouse {
        id: Id,
        x: i32,
        y: i32,
        button: Option<Button>,
        up: bool,
        clicks: i32,
        mods: u32,
    },
    MouseLeave {
        id: Id,
    },
    Wheel {
        id: Id,
        x: i32,
        y: i32,
        dx: i32,
        dy: i32,
        mods: u32,
    },
    /// IME: commit text / show a preedit (empty = cancel).
    Commit {
        id: Id,
        text: String,
    },
    Preedit {
        id: Id,
        text: String,
        cursor: u32,
    },
    /// Find in page: a new `text` starts over; `next` steps.
    Find {
        id: Id,
        text: String,
        forward: bool,
        next: bool,
    },
    FindStop {
        id: Id,
    },
    /// Run JavaScript in the main frame. A script reports back through
    /// `console.log(REPLY + tag + "\n" + text)` → [`Event::Reply`].
    Js {
        id: Id,
        code: String,
    },
    /// Run JavaScript in the focused frame (else the main frame): Ctrl-c reads a
    /// selection that may sit in an iframe.
    JsFocused {
        id: Id,
        code: String,
    },
    /// Light or dark (`prefers-color-scheme`) for every browser.
    Scheme {
        dark: bool,
    },
    Quit,
}

impl Cmd {
    /// After this command the host asks CEF to paint the whole view again
    /// (`invalidate`): an off-screen browser told only `WasResized` (or shown
    /// again) can paint nothing at the new size until something else repaints
    /// it (his "Alt-f back to the column: blank until I move focus"). The
    /// browser to repaint, if any.
    pub fn repaints(&self) -> Option<Id> {
        match *self {
            Cmd::Resize { id, .. } | Cmd::Hidden { id, hidden: false } => Some(id),
            _ => None,
        }
    }
}

/// host → valerie.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "e", rename_all = "snake_case")]
pub enum Event {
    /// CEF initialised; commands are taken from here on (earlier ones queue).
    Ready {
        version: String,
    },
    /// The page is `w` x `h` device px. Followed by BGRA: `w * h * 4` bytes, or, with
    /// `rect` (`[x, y, w, h]`, inside the page), only that rectangle's rows, packed,
    /// to be written over the previous frame (see [`Event::pixel_len`]).
    Frame {
        id: Id,
        w: u32,
        h: u32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rect: Option<[u32; 4]>,
    },
    Url {
        id: Id,
        url: String,
    },
    Title {
        id: Id,
        title: String,
    },
    Loading {
        id: Id,
        loading: bool,
        back: bool,
        forward: bool,
    },
    /// The page focused (true) or left (false) a text input: vimium-style keys
    /// go to the page while it is true.
    Editable {
        id: Id,
        on: bool,
    },
    /// The pointer's shape over the page (`pointer`, `hand`, `text`, …).
    Cursor {
        id: Id,
        kind: String,
    },
    Found {
        id: Id,
        count: i32,
        current: i32,
        last: bool,
    },
    /// What a [`Cmd::Js`] script sent back (see [`REPLY`]).
    Reply {
        id: Id,
        tag: String,
        text: String,
    },
    /// A failed load (`code` is Chromium's net error).
    LoadError {
        id: Id,
        url: String,
        code: i32,
        text: String,
    },
    Error {
        msg: String,
    },
    /// A link or script asked for a new tab (`target=_blank`, a middle click, a
    /// plain `window.open`): valerie opens it in this column. `foreground`: switch
    /// to it. Popups with window features (an OAuth sign-in) are not this: they
    /// load in the page that asked, as before.
    NewTab {
        id: Id,
        url: String,
        foreground: bool,
    },
    /// The popup (a `<select>`'s list) of browser `id` closed: its dmabuf subsurface goes.
    PopupGone {
        id: Id,
    },
    /// The page's icon, a PNG of about 32 px, as hex ([`hex`] / [`unhex`]).
    Favicon {
        id: Id,
        png: String,
    },
}

pub mod dmabuf;
mod keys;
mod pipe;
mod url;

pub use keys::{mods, vk};
pub use pipe::{REPLY, hex, read_cmd, read_event, unhex, write_cmd, write_event};
pub use url::{js_string, normalize_url, strip_host_zoom};

#[cfg(test)]
mod tests;
