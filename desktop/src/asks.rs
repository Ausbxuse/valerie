//! Who asks for a frame, named for the frame log (gpui_linux's `asks`): every request for a frame
//! goes through `frame(window, site)`, and what notifies the shell is counted by `note(site)`, so
//! a window that draws while nothing changes says which call site keeps it drawing.

use gpui::Window;

/// `site` asks for the next frame, for the view being drawn.
pub fn frame(window: &Window, site: &'static str) {
    note(site);
    window.request_animation_frame();
}

/// `site` asked for a frame (a clock's tick, a notify of the shell).
pub fn note(site: &'static str) {
    gpui_linux::asks::note(site);
}
