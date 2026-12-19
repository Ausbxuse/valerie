//! A cell's colours on screen: the 256-colour palette over iter-864's terminal ANSI colours and the theme's text, page and accent, with inverse, dim and the selection applied.

use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use gpui::Hsla;

use crate::theme::{TERM_DARK, TERM_LIGHT, TERM_LIGHT_BG, TERM_LIGHT_FG, Theme, hex};

pub struct Palette {
    ansi: [u32; 16],
    pub fg: Hsla,
    pub bg: Hsla,
    pub cursor: Hsla,
    selection: Hsla,
    selection_fg: Hsla,
    dim: f32,
}

impl Palette {
    pub fn new(t: &Theme) -> Self {
        let c = if t.dark { &TERM_DARK } else { &TERM_LIGHT };
        Palette {
            ansi: c.ansi,
            fg: if t.dark {
                t.text
            } else {
                hex(TERM_LIGHT_FG, 1.0)
            },
            bg: if t.dark {
                t.page
            } else {
                hex(TERM_LIGHT_BG, 1.0)
            },
            cursor: t.accent,
            selection: hex(c.selection, 1.0),
            selection_fg: hex(c.selection_fg, 1.0),
            dim: c.dim,
        }
    }

    /// A colour as the program asked for it; `None` is the default ground (left unpainted).
    fn colour(&self, c: Color) -> Option<Hsla> {
        match c {
            Color::Spec(rgb) => {
                let v = (u32::from(rgb.r) << 16) | (u32::from(rgb.g) << 8) | u32::from(rgb.b);
                Some(hex(v, 1.0))
            }
            Color::Indexed(i) => Some(hex(indexed(&self.ansi, i), 1.0)),
            Color::Named(n) => self.named(n),
        }
    }

    fn named(&self, n: NamedColor) -> Option<Hsla> {
        let v = n as usize;
        let dim = NamedColor::DimBlack as usize..=NamedColor::DimWhite as usize;
        match n {
            NamedColor::Background => None,
            NamedColor::Cursor => Some(self.cursor),
            _ if v < 16 => Some(hex(self.ansi[v], 1.0)),
            _ if dim.contains(&v) => Some(hex(self.ansi[v - dim.start()], self.dim)),
            NamedColor::DimForeground => Some(self.fg.opacity(self.dim)),
            _ => Some(self.fg),
        }
    }

    /// A cell's (text, ground): inverse swaps them, dim fades the text, a selected cell
    /// takes the selection's colours. A `None` ground is the page.
    pub fn cell(&self, cell: &Cell, selected: bool) -> (Hsla, Option<Hsla>) {
        if selected {
            return (self.selection_fg, Some(self.selection));
        }
        let fg = self.colour(cell.fg).unwrap_or(self.fg);
        let bg = self.colour(cell.bg);
        let (fg, bg) = match cell.flags.contains(Flags::INVERSE) {
            true => (bg.unwrap_or(self.bg), Some(fg)),
            false => (fg, bg),
        };
        match cell.flags.contains(Flags::DIM) {
            true => (fg.opacity(self.dim), bg),
            false => (fg, bg),
        }
    }
}

/// Palette entry 0–255 as `0xRRGGBB`: the 16 ANSI colours, the xterm 6×6×6 cube, the greys.
fn indexed(ansi: &[u32; 16], i: u8) -> u32 {
    match i {
        0..=15 => ansi[usize::from(i)],
        16..=231 => {
            let n = i - 16;
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * u32::from(v) };
            (level(n / 36) << 16) | (level((n / 6) % 6) << 8) | level(n % 6)
        }
        232..=255 => {
            let g = 8 + 10 * u32::from(i - 232);
            (g << 16) | (g << 8) | g
        }
    }
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::term::cell::{Cell, Flags};
    use alacritty_terminal::vte::ansi::{Color, NamedColor};

    use super::{Palette, indexed};
    use crate::theme::{TERM_DARK, Theme, hex};

    #[test]
    fn indexed_table() {
        let a = &TERM_DARK.ansi;
        let table = [
            (1, 0xe38b96),
            (13, 0xb4befe),
            (16, 0x000000),
            (21, 0x0000ff),
            (67, 0x5f87af),
            (196, 0xff0000),
            (231, 0xffffff),
            (232, 0x080808),
            (255, 0xeeeeee),
        ];
        for (i, want) in table {
            assert_eq!(indexed(a, i), want, "{i}");
        }
    }

    #[test]
    fn cells_table() {
        let t = Theme::dark();
        let p = Palette::new(&t);
        let cell = |fg, bg, flags| Cell {
            fg,
            bg,
            flags,
            ..Cell::default()
        };
        let fg = Color::Named(NamedColor::Foreground);
        let bg = Color::Named(NamedColor::Background);
        let red = Color::Named(NamedColor::Red);
        let none = Flags::empty();
        let table = [
            (cell(fg, bg, none), false, (t.text, None)),
            (cell(red, bg, none), false, (hex(0xe38b96, 1.0), None)),
            (cell(fg, bg, Flags::INVERSE), false, (t.page, Some(t.text))),
            (
                cell(red, Color::Indexed(4), Flags::INVERSE),
                false,
                (hex(0x77bdfb, 1.0), Some(hex(0xe38b96, 1.0))),
            ),
            (
                cell(fg, bg, none),
                true,
                (hex(0xe6e4f0, 1.0), Some(hex(0x3a3842, 1.0))),
            ),
            (cell(fg, bg, Flags::DIM), false, (t.text.opacity(0.6), None)),
        ];
        for (c, selected, want) in table {
            assert_eq!(p.cell(&c, selected), want, "{:?} {:?}", c.fg, c.flags);
        }
    }
}
