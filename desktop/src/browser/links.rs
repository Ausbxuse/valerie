//! A link clicked anywhere in a window (an agent's reply): that window's shell opens it in its
//! browser column; a window without one hands it to the system's browser.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyWindowHandle, App, Global, Window};

type Opener = Rc<dyn Fn(String, &mut Window, &mut App)>;

#[derive(Default)]
struct Links(HashMap<AnyWindowHandle, Opener>);

impl Global for Links {}

/// Links clicked in `window` go to `open` from now on.
pub fn on_link(
    window: &Window,
    cx: &mut App,
    open: impl Fn(String, &mut Window, &mut App) + 'static,
) {
    let handle = window.window_handle();
    cx.default_global::<Links>().0.insert(handle, Rc::new(open));
}

/// Opens `url`, clicked in `window`.
pub fn open(url: &str, window: &mut Window, cx: &mut App) {
    let handle = window.window_handle();
    let opener = cx
        .try_global::<Links>()
        .and_then(|l| l.0.get(&handle).cloned());
    match opener {
        Some(open) => open(url.to_string(), window, cx),
        None => cx.open_url(url),
    }
}
