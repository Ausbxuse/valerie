//! A pane's output into its screen, as iter-864's PaneTerminal fed it: whole characters only to
//! the emulator (tmux splits output anywhere), tmux passthrough taken out in order, its queries
//! answered and its OSC 1337 pictures placed at the cursor, their cells tagged.

use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::TermMode;
use alacritty_terminal::term::cell::Hyperlink;

use super::images::{self, Decoded, Piece};
use super::screen::Screen;

impl Screen {
    /// Feeds the pane's output; true when a program in it rang the bell.
    pub fn feed(&mut self, bytes: &[u8]) -> bool {
        let mut buf = std::mem::take(&mut self.held);
        buf.extend_from_slice(bytes);
        let (pieces, used) = images::split(&buf);
        let tail = if used == buf.len() {
            incomplete_utf8_tail(&buf)
        } else {
            0
        };
        let last = pieces.len().saturating_sub(1);
        for (i, piece) in pieces.into_iter().enumerate() {
            match piece {
                Piece::Text(t) if i == last => self.text(&t[..t.len() - tail.min(t.len())]),
                Piece::Text(t) => self.text(t),
                Piece::Pass(body) => self.passthrough(&body),
            }
        }
        self.held = buf[used - tail..].to_vec();
        self.bell.rang()
    }

    /// Text to the emulator; a full-screen program that came or went takes its pictures along.
    fn text(&mut self, t: &[u8]) {
        let alt = self.term.mode().contains(TermMode::ALT_SCREEN);
        self.parser.advance(&mut self.term, t);
        if alt != self.term.mode().contains(TermMode::ALT_SCREEN) {
            self.pictures.clear();
        }
    }

    fn passthrough(&mut self, body: &[u8]) {
        if let Some(r) = images::reply_to(body) {
            self.replies.extend_from_slice(r);
            return;
        }
        // a full-screen program's overlay (yazi's preview) arriving after it left the
        // alternate screen would land on the shell's: dropped
        let alt = self.term.mode().contains(TermMode::ALT_SCREEN);
        let Some(iip) = images::parse_iip(body).filter(|i| !i.stay || alt) else {
            return;
        };
        let avail = (self.term.columns() as u16, self.term.screen_lines() as u16);
        if let Some(pic) = images::decode(&iip, avail) {
            self.place(pic, iip.stay);
        }
    }

    /// `pic` at the cursor: the cells of its box (cut at the screen's edges) tagged; unless
    /// `stay`, the screen scrolls so it fits and the cursor ends on its last row, right of it.
    fn place(&mut self, pic: Decoded, stay: bool) {
        let screen = self.term.screen_lines() as i32;
        let cols = self.term.columns() as i32;
        let (w, h) = (pic.cols, pic.rows);
        if !stay {
            let over = self.term.grid().cursor.point.line.0 + i32::from(h) - screen;
            if over > 0 {
                let mut b = vec![b'\n'; over as usize];
                b.extend_from_slice(format!("\x1b[{over}A").as_bytes());
                self.parser.advance(&mut self.term, &b);
            }
        }
        let n = self.pictures.add(pic);
        let grid = self.term.grid_mut();
        let at = grid.cursor.point;
        for dy in 0..i32::from(h).min(screen - at.line.0) {
            for dx in 0..i32::from(w).min(cols - at.column.0 as i32) {
                let uri = images::tag(n, dx as u16, dy as u16);
                let cell = &mut grid[Line(at.line.0 + dy)][Column(at.column.0 + dx as usize)];
                cell.set_hyperlink(Some(Hyperlink::new(Some("valerie-image"), uri)));
            }
        }
        if !stay {
            let mv = format!("\x1b[{}B\x1b[{w}C", h.saturating_sub(1));
            self.parser.advance(&mut self.term, mv.as_bytes());
        }
        self.pictures.prune(self.term.grid());
    }
}

/// Bytes at the end of `b` that start a UTF-8 character not yet complete.
fn incomplete_utf8_tail(b: &[u8]) -> usize {
    for back in 1..=b.len().min(3) {
        let x = b[b.len() - back];
        if x & 0xC0 == 0x80 {
            continue;
        }
        let need = match x {
            0xC2..=0xDF => 2,
            0xE0..=0xEF => 3,
            0xF0..=0xF4 => 4,
            _ => return 0,
        };
        return if back < need { back } else { 0 };
    }
    0
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
