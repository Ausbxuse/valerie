//! The shown pane's screen: alacritty_terminal's emulator fed with the pane's output, replaced by a tmux snapshot when re-read, scrolled through its scrollback, and its mouse selection.

use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Processor};

use super::bell::{Bell, Emu};
use super::session::{HISTORY, INPUT_MODES, Snapshot};

/// The characters that end a word for a double click (Ghostty's `selection-word-chars`).
const WORD_BOUNDARY: &str = " \t'\"│`|:;,()[]{}<>$";

pub struct Screen {
    pub term: Emu,
    pub(super) bell: Bell,
    pub(super) parser: Processor,
    /// An unfinished UTF-8 character or passthrough a chunk ended with (tmux splits output
    /// anywhere).
    pub(super) held: Vec<u8>,
    /// Inline pictures on the screen and in the scrollback.
    pub pictures: super::pictures::Pictures,
    /// Answers to queries a program sent past tmux, to type into the pane.
    pub replies: Vec<u8>,
    /// Pixels the view sits above its display offset's top line (a part row, `glide`).
    pub frac: f32,
}

struct Size(u16, u16);

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.screen_lines()
    }
    fn screen_lines(&self) -> usize {
        usize::from(self.1.max(1))
    }
    fn columns(&self) -> usize {
        usize::from(self.0.max(1))
    }
}

impl Screen {
    pub fn new(cols: u16, rows: u16) -> Self {
        let config = Config {
            scrolling_history: HISTORY,
            semantic_escape_chars: WORD_BOUNDARY.into(),
            // a program that asks for none gets a beam (the user's Ghostty); copy mode's is a block
            default_cursor_style: steady(CursorShape::Beam),
            vi_mode_cursor_style: Some(steady(CursorShape::Block)),
            ..Config::default()
        };
        let bell = Bell::default();
        Screen {
            term: Term::new(config, &Size(cols, rows), bell.clone()),
            bell,
            parser: Processor::new(),
            held: Vec::new(),
            pictures: Default::default(),
            replies: Vec::new(),
            frac: 0.0,
        }
    }

    /// Replaces the screen (and the scrollback, when the snapshot has it) with tmux's.
    pub fn reload(&mut self, s: &Snapshot) {
        self.held.clear();
        self.pictures.clear();
        self.frac = 0.0;
        self.parser = Processor::new();
        self.term.resize(Size(s.cols, s.rows));
        if let Some(history) = &s.history {
            self.parser.advance(&mut self.term, b"\x1bc");
            if !history.is_empty() {
                self.parser
                    .advance(&mut self.term, &history_bytes(history, s.rows));
            }
        }
        let alt = self.term.mode().contains(TermMode::ALT_SCREEN);
        let mut buf = Vec::with_capacity(s.screen.len() + 64);
        if alt != s.alternate {
            let flip: &[u8] = if s.alternate {
                b"\x1b[?1049h"
            } else {
                b"\x1b[?1049l"
            };
            buf.extend_from_slice(flip);
        }
        let mut lines = s.screen.split(|&b| b == b'\n');
        for row in 0..s.rows {
            buf.extend_from_slice(format!("\x1b[{};1H\x1b[0m\x1b[2K", row + 1).as_bytes());
            buf.extend_from_slice(lines.next().unwrap_or_default());
        }
        let (x, y) = s.cursor;
        let show = if s.cursor_visible { 'h' } else { 'l' };
        for mode in INPUT_MODES {
            let on = if s.modes.contains(&mode) { 'h' } else { 'l' };
            buf.extend_from_slice(format!("\x1b[?{mode}{on}").as_bytes());
        }
        // A capture carries no cursor shape: without the last one a beam came back as a block.
        let style = s.cursor_style;
        let tail = format!(
            "\x1b[0m\x1b[{};{}H\x1b[?25{show}\x1b[{style} q",
            y + 1,
            x + 1
        );
        buf.extend_from_slice(tail.as_bytes());
        self.parser.advance(&mut self.term, &buf);
    }

    pub fn alt_screen(&self) -> bool {
        self.term.mode().contains(TermMode::ALT_SCREEN)
    }

    /// The program asked for mouse reports: Some(SGR encoding or not).
    pub fn mouse_reports(&self) -> Option<bool> {
        let mode = *self.term.mode();
        mode.intersects(TermMode::MOUSE_MODE)
            .then(|| mode.contains(TermMode::SGR_MOUSE))
    }

    pub fn bracketed_paste(&self) -> bool {
        self.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    /// Scrolls the view `lines` into the scrollback (negative: back towards the bottom).
    pub fn scroll(&mut self, lines: i32) {
        self.frac = 0.0;
        self.term.scroll_display(Scroll::Delta(lines));
    }

    pub fn scroll_to_bottom(&mut self) {
        self.frac = 0.0;
        self.term.scroll_display(Scroll::Bottom);
    }

    /// Moves the view `dpx` px into the scrollback (negative: towards the bottom), smoothly.
    pub fn glide(&mut self, dpx: f32, lh: f32) {
        let grid = self.term.grid();
        let (offset, history) = (grid.display_offset(), grid.history_size());
        let (to, frac) = super::glide::glide(offset, self.frac, history, dpx, lh);
        self.term
            .scroll_display(Scroll::Delta(to as i32 - offset as i32));
        self.frac = frac;
    }

    /// Scrolls `lines` into the scrollback; false when the view was already at that end.
    pub fn scroll_moves(&mut self, lines: i32) -> bool {
        let before = self.term.grid().display_offset();
        self.scroll(lines);
        self.term.grid().display_offset() != before
    }

    pub fn rows(&self) -> usize {
        self.term.screen_lines()
    }

    /// Starts a selection of unit `ty` at the view's (row, column), on the cell's `right` half
    /// or not.
    pub fn select_from(&mut self, row: usize, col: usize, right: bool, ty: SelectionType) {
        let at = self.point(row, col);
        self.term.selection = Some(Selection::new(ty, at, side(right)));
    }

    pub fn select_to(&mut self, row: usize, col: usize, right: bool) {
        let at = self.point(row, col);
        if let Some(sel) = self.term.selection.as_mut() {
            sel.update(at, side(right));
        }
    }

    /// The screen's last `n` lines with text, trailing blanks dropped (the overview's preview).
    pub fn tail(&self, n: usize) -> Vec<String> {
        let g = self.term.grid();
        let rows = (0..g.screen_lines() as i32).map(|r| {
            let row = &g[Line(r)];
            let text: String = (0..g.columns()).map(|c| row[Column(c)].c).collect();
            text.trim_end().to_string()
        });
        let mut rows: Vec<String> = rows.collect();
        while rows.last().is_some_and(String::is_empty) {
            rows.pop();
        }
        rows.split_off(rows.len().saturating_sub(n))
    }

    /// The selected text, if anything is selected.
    pub fn selected(&self) -> Option<String> {
        self.term.selection_to_string().filter(|s| !s.is_empty())
    }

    /// The selection's cells on the view, as (row, first column, last column) per row.
    pub fn selected_spans(&self) -> Vec<(usize, usize, usize)> {
        let Some(r) = self
            .term
            .selection
            .as_ref()
            .and_then(|s| s.to_range(&self.term))
        else {
            return Vec::new();
        };
        let g = self.term.grid();
        let (off, last) = (g.display_offset() as i32, g.columns().saturating_sub(1));
        let span = |line: i32| match (line == r.start.line.0, line == r.end.line.0) {
            _ if r.is_block => (r.start.column.0, r.end.column.0),
            (first, end) => (
                if first { r.start.column.0 } else { 0 },
                if end { r.end.column.0 } else { last },
            ),
        };
        (0..g.screen_lines())
            .filter_map(|row| {
                let line = row as i32 - off;
                (r.start.line.0 <= line && line <= r.end.line.0).then(|| {
                    let (c0, c1) = span(line);
                    (row, c0, c1.max(c0))
                })
            })
            .collect()
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    /// A view cell as a grid point, clamped to the grid.
    fn point(&self, row: usize, col: usize) -> Point {
        let g = self.term.grid();
        let row = row.min(g.screen_lines().saturating_sub(1));
        let line = i32::try_from(row).unwrap_or(0) - i32::try_from(g.display_offset()).unwrap_or(0);
        Point::new(Line(line), Column(col.min(g.columns().saturating_sub(1))))
    }
}

fn steady(shape: CursorShape) -> CursorStyle {
    CursorStyle {
        shape,
        blinking: false,
    }
}

fn side(right: bool) -> Side {
    if right { Side::Right } else { Side::Left }
}

/// The scrollback typed as a stream, so long lines wrap as they did, then enough newlines to
/// push its last line off the screen.
fn history_bytes(h: &[u8], rows: u16) -> Vec<u8> {
    let h = h.strip_suffix(b"\n").unwrap_or(h);
    let mut buf = Vec::with_capacity(h.len() + 8 * usize::from(rows));
    for line in h.split(|&b| b == b'\n') {
        buf.extend_from_slice(b"\x1b[0m");
        buf.extend_from_slice(line);
        buf.extend_from_slice(b"\x1b[0m\r\n");
    }
    buf.extend(std::iter::repeat_n(b'\n', usize::from(rows.max(1)) - 1));
    buf.extend_from_slice(b"\x1b[H");
    buf
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::index::{Column, Line};

    use alacritty_terminal::vte::ansi::CursorShape;

    use super::Screen;

    #[test]
    fn the_cursor_is_a_beam_until_a_program_asks_and_a_block_in_copy_mode() {
        let mut s = Screen::new(10, 2);
        for (asked, want) in [
            ("", CursorShape::Beam),
            ("\x1b[2 q", CursorShape::Block),
            ("\x1b[4 q", CursorShape::Underline),
            ("\x1b[0 q", CursorShape::Beam),
            ("\x1b[2 q\x1bc", CursorShape::Beam),
        ] {
            s.feed(asked.as_bytes());
            assert_eq!(s.term.cursor_style().shape, want, "{asked:?}");
        }
        s.term.toggle_vi_mode();
        assert_eq!(s.term.cursor_style().shape, CursorShape::Block);
    }

    #[test]
    fn a_character_split_across_chunks_survives() {
        let mut s = Screen::new(10, 2);
        s.feed(b"x\xe6\xbc");
        s.feed(b"\xa2y");
        let row = &s.term.grid()[Line(0)];
        let row: String = [0, 1, 3].iter().map(|&c| row[Column(c)].c).collect();
        assert_eq!(row, "x\u{6f22}y");
    }
}
