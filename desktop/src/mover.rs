//! What moves on a clock (a turning mark, a shimmer) as a view of its own, and what stands still
//! around it kept through the clock's frames: gpui draws a notified view's ancestors again, so a
//! tick of a mark inside the thread or the bar rebuilt the whole thread or bar (~2-3 ms a tick
//! at 2560x1600), and a column's own tick read as a change of the column drew the whole window.
//!
//! API: `mover(key, draw)`: `draw` (which arms its clock, `motion::mark_clock`) as its own view
//! (`live` when it reads the app);
//! `keep(key, draw)`: a full-width part drawn from its last frame through pure ticks (`still`);
//! `Place` (`mark`, `clear`) and `over(place, el)`: a mover drawn over the place another view
//! keeps for it, so that view stays out of the tick altogether.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyView, App, AppContext, Bounds, Context, Element, ElementId, Entity,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Render, Style, Window,
    canvas, div, prelude::*,
};

type Draw = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;

/// A part drawn as a view of its own, by what its owner handed it this frame.
#[derive(Default)]
struct Part {
    draw: Option<Draw>,
}

impl Render for Part {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.draw.clone() {
            Some(draw) => draw(window, cx),
            None => div().into_any_element(),
        }
    }
}

/// The element that draws a `Part`: its view, kept under `key` while it is drawn.
pub struct Own {
    key: ElementId,
    draw: Draw,
    kept: bool,
}

/// `draw` (which arms its clock, e.g. `motion::mark_clock`) as a view of its own under `key`
/// (unique among its siblings): the clock's tick redraws this view, and no observer of the one
/// around it hears of it.
pub fn mover(key: impl Into<ElementId>, draw: impl Fn() -> AnyElement + 'static) -> Own {
    let draw: Draw = Rc::new(move |_, _| draw());
    Own {
        key: key.into(),
        draw,
        kept: false,
    }
}

/// [`mover`], for a part drawn from what it reads as it is drawn (the corner's easing readings).
pub fn live(
    key: impl Into<ElementId>,
    draw: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> Own {
    Own {
        key: key.into(),
        draw: Rc::new(draw),
        kept: false,
    }
}

/// `draw` as a view of its own under `key`, as wide as its parent: drawn from its last frame
/// through pure ticks (`still::era`), afresh on every real frame or when a mover in it moves.
pub fn keep(
    key: impl Into<ElementId>,
    draw: impl Fn(&mut Window, &mut App) -> AnyElement + 'static,
) -> Own {
    Own {
        key: key.into(),
        draw: Rc::new(draw),
        kept: true,
    }
}

impl IntoElement for Own {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Own {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.key.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let id = id.expect("a part has a key");
        let view = window.with_element_state(id, |kept: Option<Entity<Part>>, _| {
            let view = kept.unwrap_or_else(|| cx.new(|_| Part::default()));
            (view.clone(), view)
        });
        let draw = self.draw.clone();
        view.update(cx, |p, _| p.draw = Some(draw));
        let view = AnyView::from(view);
        let view = match self.kept {
            true => view.kept(crate::still::era()),
            false => view,
        };
        let mut el = view.into_any_element();
        (el.request_layout(window, cx), el)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        el: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) {
        el.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        el: &mut AnyElement,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        el.paint(window, cx);
    }
}

/// Where a view keeps room for a mover drawn over it: the room's bounds as last laid out.
#[derive(Clone, Default)]
pub struct Place(Rc<Cell<Option<Bounds<Pixels>>>>);

impl Place {
    /// The room in window coordinates after its last layout.
    pub fn bounds(&self) -> Option<Bounds<Pixels>> {
        self.0.get()
    }

    /// Fills the room and records where it is laid out.
    pub fn mark(&self) -> impl IntoElement + use<> {
        let at = self.0.clone();
        canvas(move |b, _, _| at.set(Some(b)), |_, _, _, _| {}).size_full()
    }

    /// The view keeping it is drawn again: no room until it marks one.
    pub fn clear(&self) {
        self.0.set(None);
    }
}

/// `el` drawn over `place` (nothing while there is none), as laid out this frame: after the view
/// that keeps the place, in front of it.
pub fn over(place: &Place, el: AnyElement) -> Over {
    Over {
        place: place.clone(),
        el: Some(el),
    }
}

pub struct Over {
    place: Place,
    el: Option<AnyElement>,
}

impl IntoElement for Over {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Over {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            position: gpui::Position::Absolute,
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let at = self.place.0.get()?;
        let mut el = self.el.take()?;
        el.layout_as_root(at.size.into(), window, cx);
        el.prepaint_at(at.origin, window, cx);
        Some(el)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        el: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(el) = el {
            el.paint(window, cx);
        }
    }
}
