//! The emulator's listener: it hears a program ring the bell (BEL outside an escape sequence, so a
//! prompt's title ending in BEL doesn't count), which marks a hidden window (iter-864 row 38).

use std::cell::Cell;
use std::rc::Rc;

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::term::Term;

#[derive(Clone, Default)]
pub struct Bell(Rc<Cell<bool>>);

impl Bell {
    /// Whether the bell rang since the last ask.
    pub fn rang(&self) -> bool {
        self.0.take()
    }
}

impl EventListener for Bell {
    fn send_event(&self, event: Event) {
        if let Event::Bell = event {
            self.0.set(true);
        }
    }
}

/// The emulated terminal, its bell heard.
pub type Emu = Term<Bell>;

#[cfg(test)]
mod tests {
    use super::super::screen::Screen;

    #[test]
    fn a_bel_rings_but_a_title_ending_in_bel_does_not() {
        let mut s = Screen::new(20, 3);
        assert!(!s.feed(b"\x1b]0;~/src\x07$ "));
        assert!(s.feed(b"done\x07"));
        assert!(!s.feed(b"more"), "heard once");
    }
}
