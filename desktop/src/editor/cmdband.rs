//! nvim's command line as a floating card near the page's foot, in the composer's look (its fill, radius, shadow and ring): as wide as the text column, raised over the text, which stays drawn under it; `:`, `/` and `?` in a quiet colour, the typed text in the editor's face; the menus hang just above it.

use gpui::{AnyElement, div, prelude::*, px};

use super::chrome::mono;
use super::ext::Cmdline;
use super::redraw::Screen;
use crate::theme::{Theme, shadows, size as sz};

/// Where the card sits in the page (px) and how its text runs.
pub struct Band {
    top: f32,
    left: f32,
    right: f32,
    cell_w: f32,
    /// Columns before the typed text: the `:` and a prompt.
    lead: usize,
}

impl Band {
    /// The card over the text column `(left, right)` (the text's margins from the page's sides),
    /// in a page `page_h` high (0 before the page is laid out: the grid's foot then).
    pub fn over(screen: &Screen, (left, right): (f32, f32), page_h: f32, cell_w: f32) -> Band {
        let grid_h = 2.0 * sz::EDIT_PAD_Y() + screen.grid.height as f32 * sz::EDIT_LINE();
        let foot = if page_h > 0.0 { page_h } else { grid_h };
        let cols = |c: &Cmdline| c.firstc.chars().count() + c.prompt.chars().count();
        let side = |m: f32| (m - sz::CMD_CARD_PAD()).max(sz::CMD_CARD_MARGIN());
        Band {
            top: foot - sz::CMD_CARD_LIFT() - sz::CMD_CARD_H(),
            left: side(left),
            right: side(right),
            cell_w,
            lead: screen.ext.cmdline.as_ref().map_or(0, cols),
        }
    }

    /// The x of the typed text's column `col`, and the foot of a menu over the card.
    pub fn above(&self, col: usize) -> (f32, f32) {
        let x = self.left + sz::CMD_CARD_PAD() + (self.lead + col) as f32 * self.cell_w;
        (x, self.top - sz::CMD_PAD())
    }

    pub fn draw(&self, c: &Cmdline, theme: &Theme) -> AnyElement {
        let (before, after) = c.split();
        let caret = div()
            .flex_none()
            .w(px(sz::EDIT_BEAM))
            .h(px(sz::EDIT_LINE()))
            .bg(theme.accent);
        let quiet = |s: &str| div().text_color(theme.text_3).child(s.to_owned());
        mono()
            .absolute()
            .left(px(self.left))
            .right(px(self.right))
            .top(px(self.top))
            .h(px(sz::CMD_CARD_H()))
            .px(px(sz::CMD_CARD_PAD()))
            .flex()
            .items_center()
            .rounded(px(sz::COMPOSER_RADIUS()))
            .bg(theme.composer)
            .shadow(shadows(&theme.composer_shadow))
            .border_1()
            .border_color(theme.composer_ring)
            .text_color(theme.text)
            .overflow_hidden()
            .child(quiet(&c.firstc))
            .child(quiet(&c.prompt))
            .child(before.to_owned())
            .child(caret)
            .child(after.to_owned())
            .into_any_element()
    }
}
