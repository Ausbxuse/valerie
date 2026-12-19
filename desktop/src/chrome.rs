//! The system bar as the window's title bar (iter-864 chrome.rs `titlebar`): mutter on Wayland
//! draws no decorations, so dragging the bar moves the window, a double-click toggles maximise
//! (GNOME's `action-double-click-titlebar`) and a right-click opens the compositor's window menu.
//! The move starts on the first drag motion, not on the press, so a double-click's second press
//! still arrives. No resize border: iter-864 kept it off on GNOME (its tilers count the border as
//! window), and sway and niri tile the window themselves.

use std::cell::Cell;

use gpui::{Div, MouseButton, prelude::*};

thread_local! {
    /// A press on the bar waiting for its first motion (kept across renders: a press can
    /// re-render the view before the motion arrives).
    static ARMED: Cell<bool> = const { Cell::new(false) };
}

/// `bar` with the title bar's pointer handling.
pub fn titlebar(bar: Div) -> Div {
    bar.on_mouse_down(MouseButton::Left, |e, window, _| {
        let double = e.click_count >= 2;
        ARMED.with(|a| a.set(!double));
        if double {
            window.zoom_window();
        }
    })
    .on_mouse_move(|e, window, _| {
        if e.pressed_button == Some(MouseButton::Left) && ARMED.with(|a| a.replace(false)) {
            window.start_window_move();
        }
    })
    .on_mouse_up(MouseButton::Left, |_, _, _| ARMED.with(|a| a.set(false)))
    .on_mouse_down(MouseButton::Right, |e, window, _| {
        window.show_window_menu(e.position)
    })
}
