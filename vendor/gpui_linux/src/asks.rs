//! valerie: who asked for each frame, for the frame log: the app counts each request for a frame
//! (a view's `request_animation_frame`, a clock's tick, a notify of its root view) under its call
//! site's name (`note`), and the frame log names a stretch's counts. Off (no frame log), a note is
//! one thread-local read.

use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static ASKS: RefCell<Option<HashMap<&'static str, u32>>> = const { RefCell::new(None) };
}

/// Counts from now on.
pub(crate) fn start() {
    ASKS.with_borrow_mut(|a| *a = Some(HashMap::new()));
}

/// The call site `site` asked for a frame.
pub fn note(site: &'static str) {
    ASKS.with_borrow_mut(|a| {
        if let Some(a) = a {
            *a.entry(site).or_default() += 1;
        }
    });
}

/// The counts since the last take.
pub(crate) fn take() -> HashMap<&'static str, u32> {
    ASKS.with_borrow_mut(|a| a.as_mut().map(std::mem::take).unwrap_or_default())
}
