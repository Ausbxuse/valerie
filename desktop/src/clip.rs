//! The clipboard, shared with the other devices (valerie-server's `/clip`): what is copied here
//! goes to the server too, and a clip copied on another device lands on this clipboard while
//! this machine is in use (iter-864's core `clip::copy`, `phone::share_copies`, `clip_set`).

use std::sync::Mutex;
use std::time::Duration;

use gpui::{App, ClipboardItem, Context, Task};
use valerie_proto::clip::{Clip, MAX, NewClip};
use valerie_proto::{Event, routes};

use crate::client;

/// Input this recent means the machine is in use (iter-864's `IN_USE`).
const IN_USE: Duration = Duration::from_secs(60);

/// The text this machine sent or took last: a clip of it isn't taken again.
static LAST: Mutex<String> = Mutex::new(String::new());

/// `item` to the clipboard, as a copy made here: the other devices get its text too.
pub fn write(item: ClipboardItem, cx: &mut App) {
    if let Some(text) = item.text() {
        share(&text);
    }
    cx.write_to_clipboard(item);
}

/// A copy made here goes to the server, off the UI thread.
fn share(text: &str) {
    if text.trim().is_empty() || text.len() > MAX || !fresh(text) {
        return;
    }
    let body = serde_json::to_value(NewClip { text: text.into() }).expect("a clip serializes");
    std::thread::spawn(move || client::post(routes::CLIP, body));
}

/// Whether `text` isn't what was sent or taken last; it is from now on.
fn fresh(text: &str) -> bool {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last == text {
        return false;
    }
    text.clone_into(&mut last);
    true
}

/// Follows the server's clip events for the view's lifetime: another device's clip is put on
/// this clipboard while the machine is in use.
pub fn follow<V: 'static>(cx: &mut Context<V>) -> Task<()> {
    let me = crate::term::link::this_machine();
    client::stream(routes::CLIP_STREAM.into(), cx, move |_, event, cx| {
        if let Event::Clip(set) = event
            && set.from != me
            && crate::calm::attended_within(IN_USE)
        {
            take(cx);
        }
    })
}

/// The clip now on the server, onto this clipboard.
fn take<V: 'static>(cx: &mut Context<V>) {
    let read = cx.background_executor().spawn(async move {
        let body = client::get(routes::CLIP).ok()?;
        serde_json::from_str::<Clip>(&body).ok()
    });
    cx.spawn(async move |_, cx| {
        let Some(clip) = read.await.filter(|c| !c.text.is_empty() && fresh(&c.text)) else {
            return;
        };
        cx.update(|cx| cx.write_to_clipboard(ClipboardItem::new_string(clip.text)));
    })
    .detach();
}
