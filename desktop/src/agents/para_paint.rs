//! A laid-out paragraph's painting (tints, the selection over them, words and formulas, the
//! hovered link's underline) and its links' clicks.

use super::*;

impl ParaEl {
    pub(super) fn draw(
        &self,
        bounds: Bounds<Pixels>,
        looks: &[Look],
        under: Option<usize>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let at = self.laid.0.borrow();
        let (rows, lh) = (&at.rows, at.lh);
        let quad = |b: &Band| {
            let corner = bounds.origin + point(px(b.x.0), px(b.y.0));
            Bounds::new(corner, size(px(b.x.1 - b.x.0), px(b.y.1 - b.y.0)))
        };
        for row in &rows.rows {
            for f in row.frags.iter().filter(|f| rows.seats[f.tag].code) {
                let x = (f.x - f.pad.0, f.x + f.ink(&rows.text) + f.pad.1);
                let (y, round) = (rows.chip(row, f), (0.0, 0.0));
                let tint = fill(quad(&Band { x, y, round }), self.colors[1]);
                window.paint_quad(tint.corner_radii(Corners::all(px(CHIP_RADIUS()))));
            }
            let bands = self.sel.as_ref().map(|s| rows.bands(row, s));
            for b in bands.iter().flatten() {
                let (l, r) = (px(b.round.0), px(b.round.1));
                window.paint_quad(fill(quad(b), self.colors[2]).corner_radii(Corners {
                    top_left: l,
                    bottom_left: l,
                    top_right: r,
                    bottom_right: r,
                }));
            }
            for f in &row.frags {
                let base = bounds.origin + point(px(f.x), px(row.base));
                let look = &looks[f.tag];
                words(f, &rows.text, look, (base, lh), window, cx);
                if under == Some(f.tag) {
                    let drop = (rows.seats[f.tag].down * 0.4).max(1.0);
                    let line = size(px(f.ink(&rows.text)), px(1.0));
                    let line = Bounds::new(base + point(px(0.0), px(drop)), line);
                    window.paint_quad(fill(line, look.color));
                }
            }
        }
    }

    /// A click on a link opens it unless its press became a drag; the hovered link changes.
    pub(super) fn listen(
        &self,
        id: &GlobalElementId,
        links: Links,
        looks: Rc<Vec<Look>>,
        window: &mut Window,
    ) {
        type Pressed = Rc<Cell<Option<usize>>>;
        let pressed = window.with_element_state(id, |was: Option<Pressed>, _| {
            let pressed = was.unwrap_or_default();
            (pressed.clone(), pressed)
        });
        let (links, view) = (Rc::new(links), window.current_view());
        let (down, areas) = (pressed.clone(), links.clone());
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, _| {
            if phase.bubble() && ev.button == MouseButton::Left {
                down.set(hovered(&areas, window));
            }
        });
        let (dragged, areas) = (self.dragged.clone(), links.clone());
        window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
            if !phase.bubble() || ev.button != MouseButton::Left {
                return;
            }
            let on = pressed.take().filter(|_| !dragged.get());
            let on = on.filter(|&tag| hovered(&areas, window) == Some(tag));
            if let Some(url) = on.and_then(|tag| looks[tag].link.clone()) {
                crate::browser::links::open(&url, window, cx);
            }
        });
        let was = hovered(&links, window);
        window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
            if phase.bubble() && hovered(&links, window) != was {
                cx.notify(view);
            }
        });
    }
}

/// The link under the pointer.
pub(super) fn hovered(links: &Links, window: &Window) -> Option<usize> {
    let over = links.iter().find(|(_, area)| area.is_hovered(window));
    over.map(|l| l.0)
}

/// A frag's words, or its formula, on `base` (the pen at the baseline).
fn words(
    f: &Frag,
    text: &str,
    look: &Look,
    (base, lh): (Point<Pixels>, f32),
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(m) = &look.math {
        let area = Bounds::new(
            base + point(px(0.0), px(m.depth - m.h)),
            size(px(m.w), px(m.h)),
        );
        let _ = window.paint_image(area, Corners::default(), m.image.clone(), 0, false);
        return;
    }
    let text = text[f.range.clone()].trim_end();
    if text.is_empty() {
        return;
    }
    let runs = [run(look, text.len())];
    let ts = window.text_system();
    let line = ts.shape_line(text.to_owned().into(), px(look.size), &runs, None);
    // gpui centres the font's box in the line: from there up to its own baseline
    let up = baseline(lh, (line.ascent.into(), line.descent.into()));
    let at = base - point(px(0.0), px(up));
    let _ = line.paint(at, px(lh), TextAlign::Left, None, window, cx);
}

/// A run of `len` bytes in `look`.
pub(super) fn run(look: &Look, len: usize) -> TextRun {
    TextRun {
        len,
        font: look.font.clone(),
        color: look.color,
        background_color: None,
        underline: None,
        strikethrough: look.strike.then(|| StrikethroughStyle {
            thickness: px(1.0),
            color: Some(look.color),
        }),
    }
}
