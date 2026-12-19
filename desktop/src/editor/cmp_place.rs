//! Where the completion floats go (iter-864's cmplook/compfix): the menu's label column on the keyword, below the caret line (above when no room); the docs flush beside it, else under it; the signature help above the caret line, never over the menu; the command line's menu above it.

use gpui::AnyElement;

use super::cmp::Cmp;
use super::cmp_doc::doc;
use super::cmp_el::{Anchor, at, label_x, menu, menu_box};
use crate::theme::Theme;
use crate::theme::decor as dc;

/// The docs panel shows at most this many lines; the signature help, `SIG_LINES`.
const DOC_LINES: usize = 16;
const SIG_LINES: usize = 6;

/// The menu's top-left corner and whether it opens below the caret line.
pub fn menu_at(a: &Anchor, (w, h): (f32, f32), icons: bool) -> (f32, f32, bool) {
    let (left, right, limit) = a.room;
    let x = (a.x - label_x(icons)).min(right - w).max(left);
    let pad = dc::CMP().pad;
    let below = a.bottom + pad + h <= limit || a.top - pad - h < 0.0;
    let y = if below {
        a.bottom + pad
    } else {
        a.top - pad - h
    };
    (x, y, below)
}

/// The docs' top-left corner beside the menu `(x, y, w, h)`: flush right of it, else flush
/// left, else under it (over it when the menu opened above), kept inside `(left, right)`.
pub fn docs_at(
    m: (f32, f32, f32, f32),
    below: bool,
    (dw, dh): (f32, f32),
    (left, right): (f32, f32),
) -> (f32, f32) {
    let (x, y, w, h) = m;
    // their hairlines share one pixel
    let gap = -1.0;
    let top = if below { y } else { y + h - dh };
    if x + w + gap + dw <= right {
        return (x + w + gap, top);
    }
    if x - gap - dw >= left {
        return (x - gap - dw, top);
    }
    let dx = x.min(right - dw).max(left);
    (dx, if below { y + h - 1.0 } else { y - dh + 1.0 })
}

/// The floats in the page: the menu and docs at `menu_a` (the keyword; `None` on the command
/// line, whose menu's foot is at `cmd`), the signature help at `sig_a` (the cursor).
pub fn floats(
    c: &Cmp,
    menu_a: Option<Anchor>,
    sig_a: Option<Anchor>,
    cmd: (f32, f32),
    cw: f32,
    t: &Theme,
) -> Vec<AnyElement> {
    let mut out = Vec::new();
    let mut taken: Option<(f32, f32, f32, f32, bool)> = None;
    let mut under = sig_a.as_ref().map_or(0.0, |a| a.bottom);
    if let Some(m) = &c.menu {
        let cap = menu_a.as_ref().map_or(f32::MAX, |a| a.room.1 - a.room.0);
        let b = menu_box(m, c.top, cw, cap);
        let (x, y, below) = match (&menu_a, m.cmdline) {
            (Some(a), false) => menu_at(a, (b.w, b.h), true),
            _ => (cmd.0 - label_x(false), cmd.1 - b.h, false),
        };
        out.push(at(menu(m, c.top, b, cw, t), (x, y)));
        taken = Some((x, y, b.w, b.h, below));
        under = under.max(y + b.h);
        let room = menu_a
            .as_ref()
            .map_or((0.0, f32::MAX), |a| (a.room.0, a.room.1));
        if let Some(d) = &c.docs {
            let (dw, dh, el) = doc(d, cw, DOC_LINES, true, t);
            let (dx, dy) = docs_at((x, y, b.w, b.h), below, (dw, dh), room);
            out.push(at(el, (dx, dy)));
            under = under.max(dy + dh);
        }
    }
    if let (Some((d, _)), Some(a)) = (&c.sig, sig_a) {
        let (sw, sh, el) = doc(d, cw, SIG_LINES, false, t);
        // as VS Code: above the caret line, the menu below it; with no room above, under
        // whatever the menu and its docs take
        let menu_above = taken.is_some_and(|m| !m.4);
        let above = !menu_above && a.top - 4.0 - sh >= 0.0;
        let y = if above { a.top - 4.0 - sh } else { under + 4.0 };
        let x = (a.x - dc::CMP().docs_pad).min(a.room.1 - sw).max(a.room.0);
        out.push(at(el, (x, y)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anchor(x: f32, top: f32) -> Anchor {
        Anchor {
            x,
            top,
            bottom: top + 20.0,
            room: (0.0, 800.0, 600.0),
        }
    }

    #[test]
    fn the_menu_opens_below_unless_there_is_no_room() {
        let (x, y, below) = menu_at(&anchor(300.0, 100.0), (200.0, 100.0), true);
        assert_eq!(
            (x, y, below),
            (300.0 - label_x(true), 120.0 + dc::CMP().pad, true)
        );
        let (_, y, below) = menu_at(&anchor(300.0, 550.0), (200.0, 100.0), true);
        assert_eq!((y, below), (550.0 - dc::CMP().pad - 100.0, false));
        // pushed left of the right edge
        let (x, _, _) = menu_at(&anchor(790.0, 100.0), (200.0, 100.0), true);
        assert_eq!(x, 600.0);
    }

    #[test]
    fn the_docs_sit_beside_the_menu_or_under_it() {
        let m = (100.0, 50.0, 200.0, 120.0);
        assert_eq!(docs_at(m, true, (250.0, 80.0), (0.0, 800.0)), (299.0, 50.0));
        assert_eq!(
            docs_at(m, false, (250.0, 80.0), (0.0, 800.0)),
            (299.0, 90.0)
        );
        let m = (500.0, 50.0, 200.0, 120.0);
        assert_eq!(docs_at(m, true, (250.0, 80.0), (0.0, 800.0)), (251.0, 50.0));
        let m = (100.0, 50.0, 200.0, 120.0);
        assert_eq!(
            docs_at(m, true, (250.0, 80.0), (0.0, 400.0)),
            (100.0, 169.0)
        );
    }
}
