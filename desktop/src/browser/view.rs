//! The browser column's gpui view: joins the shared host when first drawn, opens the active
//! tab's page at the page box's size (resized as the column is), draws its newest frame, and
//! shows the host's state when there is no page to draw.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc;

use browser_wire::{Cmd, Id};
use gpui::{
    Bounds, Context, FocusHandle, Focusable, ObjectFit, Pixels, RenderImage, Window, canvas, div,
    img, prelude::*, px,
};

use super::field::Field;
use super::field::PageIme;
use super::keys::VimKeys;
use super::launch::{Places, find_binary};
use super::page::{Page, Sent};
use super::ring::Ring;
use super::shared::Shared;
use crate::term::copied::Copied;
use crate::theme::Theme;

pub struct BrowserView {
    pub(super) focus: FocusHandle,
    pub(super) host: Option<Rc<Shared>>,
    /// The active tab; the others are parked in `ring`, alive and hidden in the host.
    pub(super) tab: Page,
    pub(super) ring: Ring<Page>,
    /// Closed tabs' addresses, the last closed last (`X` reopens it).
    pub(super) closed: Vec<String>,
    /// Ctrl was held at the last click: a new tab it asks for goes to the system's browser.
    pub(super) ctrl_click: bool,
    /// Why there is no host (not found, exited); None while starting or running.
    pub(super) down: Option<(String, String)>,
    /// The page's box in the window, as last painted (mouse positions are within it).
    pub(super) bounds: Rc<Cell<Bounds<Pixels>>>,
    /// Page zoom: CSS px are this many logical px (`VALERIE_BROWSER_ZOOM`, else `[browser] zoom`, 0.8).
    pub(super) zoom: f32,
    pub(super) default_zoom: f32,
    /// Link hints show: typed letters pick one.
    pub(super) hints: bool,
    /// Find's query (`n` / `N` step through it).
    pub(super) query: String,
    pub(super) vim: VimKeys,
    /// The input method's text composed into the page.
    pub(super) ime: PageIme,
    pub(super) field: Option<Field>,
    /// A passing note in the page's corner (`Ctrl-d`'s "bookmarked …").
    pub(super) note: Copied,
    /// The draw owed for news that waits for the page's next frame (events.rs).
    pub(super) late: Option<gpui::Task<()>>,
}

impl BrowserView {
    /// A column with the address field open, for the first place to go.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let zoom = std::env::var("VALERIE_BROWSER_ZOOM")
            .ok()
            .and_then(|z| z.trim().parse().ok());
        let zoom = zoom.or_else(|| crate::config::number("browser", "zoom"));
        let zoom = zoom
            .filter(|z: &f32| (0.25..=5.0).contains(z))
            .unwrap_or(0.8);
        BrowserView {
            focus: cx.focus_handle(),
            host: None,
            tab: Page::default(),
            ring: Ring::default(),
            closed: Vec::new(),
            ctrl_click: false,
            down: None,
            bounds: Rc::default(),
            zoom,
            default_zoom: zoom,
            hints: false,
            query: String::new(),
            vim: VimKeys::default(),
            ime: PageIme::default(),
            field: Some(Field::address("", false)),
            note: Copied::default(),
            late: None,
        }
    }

    /// Goes to `url` (already a URL): the page opens at the next paint, or navigates.
    pub(super) fn go(&mut self, url: String, window: &Window, cx: &mut Context<Self>) {
        self.tab.url = url.clone();
        match (&self.host, self.tab.sent.get()) {
            (Some(host), Some(_)) => host.send(Cmd::Navigate {
                id: self.tab.id,
                url,
            }),
            (None, _) if self.down.is_none() => self.start(window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// Goes to `url` (a link from elsewhere in the app), the address field closed.
    pub fn open_url(&mut self, url: &str, window: &Window, cx: &mut Context<Self>) {
        self.field = None;
        self.end_hints();
        self.go(url.to_string(), window, cx);
    }

    /// After "The browser stopped.": a new host, back at the last address.
    pub(super) fn restart(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.down = None;
        self.tab.frame = None;
        let url = self.tab.url.clone();
        self.go(url, window, cx);
    }

    fn start(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(bin) = find_binary(&Places::here(), Path::is_file) else {
            self.down = Some((
                "The browser engine is not installed.".into(),
                "valerie-browser (CEF) was not found next to valerie, on PATH or in $VALERIE_BROWSER.".into(),
            ));
            return;
        };
        let dark = Theme::current(window).bg == Theme::dark().bg;
        match Shared::get(&bin, dark) {
            Ok(host) => {
                self.host = Some(host);
                let url = std::mem::take(&mut self.tab.url);
                self.tab = self.attach(url, cx);
                self.activated();
            }
            Err(e) => {
                self.down = Some((
                    "The browser stopped.".into(),
                    format!("{e}\nr starts it again."),
                ))
            }
        }
    }

    /// The page's address (the session keeps it).
    pub fn url(&self) -> &str {
        &self.tab.url
    }

    fn page_el(&self, t: &Theme, scale: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let tx = self
            .host
            .as_ref()
            .filter(|_| !self.tab.url.is_empty())
            .map(|h| h.sender());
        let (sent, bounds, zoom, url, id) = (
            self.tab.sent.clone(),
            self.bounds.clone(),
            self.zoom,
            self.tab.url.clone(),
            self.tab.id,
        );
        let sizer = canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                bounds.set(b);
                if let Some(tx) = tx {
                    size_page(&tx, &sent, (id, &url), b, window.scale_factor(), zoom);
                }
            },
        )
        .absolute()
        .size_full();
        let mut page = div()
            .id("browser-page")
            .relative()
            .flex_1()
            .w_full()
            .overflow_hidden();
        page = page.child(sizer);
        if self.field.is_none() {
            page = page.child(crate::typing::input_layer(self.focus.clone(), cx.entity()));
        }
        if let Some(frame) = self.tab.frame.clone() {
            page = page.child(self.frame_el(frame, scale));
        } else if let Some(down) = &self.down {
            page = page.child(super::strip::note(t, down));
        }
        page = page.children(self.note.layers(0.0, t));
        page = page.children(self.addr_list(t, cx));
        Self::on_mouse(page, cx)
    }
}

impl BrowserView {
    /// The newest frame over the page box; one of another size (CEF still painting a resize)
    /// scaled evenly at the top left on the page's own background (edge.rs).
    fn frame_el(&self, frame: Arc<RenderImage>, scale: f32) -> gpui::Div {
        let b = self.bounds.get().size;
        let dev = |l: Pixels| (f32::from(l) * scale).round() as u32;
        let stale = super::edge::stale(&frame, dev(b.width), dev(b.height));
        // The sheet clips to its box, not to its round corners: what reaches them is rounded here.
        let r = px(crate::theme::size::SHEET_RADIUS());
        let pic = img(frame.clone()).absolute().top_0().left_0();
        let ground = div().absolute().size_full().rounded_b(r);
        match stale {
            None => ground.child(pic.size_full().object_fit(ObjectFit::Cover).rounded_b(r)),
            Some((k, bg)) => {
                let s = frame.size(0);
                let side = |d: i32| px(d as f32 * k / scale);
                let (w, h) = (side(s.width.0), side(s.height.0));
                let foot = h + r > b.height;
                let pic = (pic.w(w).h(h))
                    .when(foot, |p| p.rounded_bl(r))
                    .when(foot && w + r > b.width, |p| p.rounded_br(r));
                ground.bg(bg).child(pic.object_fit(ObjectFit::Fill))
            }
        }
    }
}

/// Opens the page at the box's size, or resizes it when the box changed.
fn size_page(
    tx: &mpsc::Sender<Cmd>,
    sent: &Cell<Sent>,
    (id, url): (Id, &str),
    b: Bounds<Pixels>,
    scale: f32,
    zoom: f32,
) {
    let css = |l: Pixels| ((f32::from(l) / zoom).round() as u32).max(1);
    let view = (css(b.size.width), css(b.size.height), scale * zoom);
    let (w, h, scale) = view;
    let cmd = match sent.get() {
        None => Cmd::Open {
            id,
            url: url.to_string(),
            w,
            h,
            scale,
        },
        Some(old) if old != view => Cmd::Resize { id, w, h, scale },
        Some(_) => return,
    };
    sent.set(Some(view));
    let _ = tx.send(cmd);
}

impl Drop for BrowserView {
    fn drop(&mut self) {
        if let Some(host) = &self.host {
            host.close(self.tab.id);
            for p in self.ring.take_parked() {
                host.close(p.id);
            }
        }
    }
}

impl Focusable for BrowserView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for BrowserView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::current(window);
        let focused = self.focus.is_focused(window);
        div()
            .id("browser")
            .key_context("Browser")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .flex()
            .flex_col()
            .children(self.strip(&t))
            .children(self.field_row(&t, focused, cx))
            .child(self.page_el(&t, window.scale_factor(), cx))
            .min_h(px(0.0))
    }
}
