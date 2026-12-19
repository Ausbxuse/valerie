//! The viewer as one gpui view: opens a file in the viewer its kind needs (a typst source as its
//! compiled PDF), reads the keys (counts, `g`, the `/` query) and hands each command on; its
//! header names the file and where in it the view is.

use std::path::{Path, PathBuf};

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyDownEvent, Window, div, prelude::*, px,
};

use super::image_view::ImageView;
use super::keys::{Cmd, KeyParser, Parsed, Table, notation};
use super::kind::{self, Kind};
use super::paper::Search;
pub use super::paper::SourcePosition;
use super::pdf_view::PdfView;
use super::typst;
use super::video_view::VideoView;
use crate::browser::events::ToAgent;
use crate::fonts;
use crate::shell::column::{Column, Header, State, Tint};
use crate::theme::{Theme, size as sz};

enum Pane {
    /// Nothing yet: a typst source compiling, or a file no viewer shows.
    None,
    Pdf(Entity<PdfView>),
    Image(Entity<ImageView>),
    Video(Entity<VideoView>),
}

pub struct ViewerView {
    source: PathBuf,
    forward: Option<Search>,
    generation: u64,
    pane: Pane,
    keys: KeyParser,
    focus: FocusHandle,
    error: Option<String>,
    /// A file kept here from another machine: the folder it is kept under and that host; the
    /// header names the host's path.
    remote: Option<(PathBuf, String)>,
}

impl ViewerView {
    /// A viewer for `path`, by its kind: PDF, picture (PNG, JPEG, GIF, WebP, SVG), video, or a
    /// typst source.
    pub fn open(path: PathBuf, _: &mut Window, cx: &mut App) -> Entity<Self> {
        cx.new(|cx| {
            let mut v = ViewerView {
                source: path.clone(),
                forward: None,
                generation: 0,
                pane: Pane::None,
                keys: KeyParser::default(),
                focus: cx.focus_handle(),
                error: None,
                remote: None,
            };
            match kind::of(&path) {
                Some(Kind::Pdf) => v.set_pane(Pane::Pdf(cx.new(|cx| PdfView::new(path, cx))), cx),
                Some(Kind::Image | Kind::Svg) => {
                    v.set_pane(Pane::Image(cx.new(|cx| ImageView::new(path, cx))), cx)
                }
                Some(Kind::Video) => {
                    v.set_pane(Pane::Video(cx.new(|cx| VideoView::new(path, cx))), cx)
                }
                Some(Kind::Typst) => v.compile(cx),
                None if typst::latex(&path) => v.compile(cx),
                None => v.error = Some("no viewer for this file".into()),
            }
            v
        })
    }

    /// The file shown is `host`'s, kept under `kept` (its root `/`).
    pub fn on_host(&mut self, kept: PathBuf, host: String) {
        self.remote = Some((kept, host));
    }

    /// The file changed (an editor saved it): read it again; a typst source compiles again.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        match &self.pane {
            _ if kind::of(&self.source) == Some(Kind::Typst) || typst::latex(&self.source) => {
                self.compile(cx)
            }
            Pane::Pdf(p) => p.update(cx, |p, cx| p.load(cx)),
            Pane::Image(p) => p.update(cx, |p, cx| p.command(&Cmd::Reload, cx)),
            Pane::Video(_) | Pane::None => {}
        }
    }

    fn set_pane(&mut self, pane: Pane, cx: &mut Context<Self>) {
        let observed = match &pane {
            Pane::Pdf(p) => {
                if kind::of(&self.source) == Some(Kind::Typst) || typst::latex(&self.source) {
                    p.update(cx, |p, cx| {
                        p.paper.path = Some(self.source.clone());
                        p.paper.pending = self.forward.take();
                        p.words_or_wait(None, cx);
                    });
                    cx.subscribe(p, |_, _, pos: &SourcePosition, cx| cx.emit(pos.clone()))
                        .detach();
                }
                let card = cx.subscribe(p, |_, _, card: &ToAgent, cx| cx.emit(card.clone()));
                card.detach();
                Some(cx.observe(p, |_, _, cx| cx.notify()))
            }
            Pane::Image(p) => Some(cx.observe(p, |_, _, cx| cx.notify())),
            Pane::Video(p) => Some(cx.observe(p, |_, _, cx| cx.notify())),
            Pane::None => None,
        };
        if let Some(o) = observed {
            o.detach();
        }
        self.pane = pane;
        cx.notify();
    }

    pub fn locate(&mut self, text: String, line: usize, col: usize, cx: &mut Context<Self>) {
        let search = Search::Forward(text, line, col);
        if let Pane::Pdf(p) = &self.pane {
            p.update(cx, |p, cx| {
                p.paper.pending = Some(search);
                p.search_paper(cx);
            });
        } else {
            self.forward = Some(search);
        }
    }

    fn compile(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        let source = self.source.clone();
        let job = cx.background_spawn(async move { typst::compile(&source) });
        cx.spawn(async move |this, cx| {
            let compiled = job.await;
            let _ = this.update(cx, |v, cx| {
                if v.generation != generation {
                    return;
                }
                v.error = compiled.as_ref().err().cloned();
                match (compiled, &v.pane) {
                    (Ok(_), Pane::Pdf(p)) => p.update(cx, |p, cx| p.load(cx)),
                    (Ok(pdf), _) => v.set_pane(Pane::Pdf(cx.new(|cx| PdfView::new(pdf, cx))), cx),
                    (Err(_), _) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn table(&self) -> Option<Table> {
        match self.pane {
            Pane::Pdf(_) => Some(Table::Pdf),
            Pane::Image(_) => Some(Table::Image),
            Pane::Video(_) => Some(Table::Video),
            Pane::None => None,
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let m = &ks.modifiers;
        let Some(table) = self.table().filter(|_| !m.alt && !m.platform) else {
            return; // the app's chords
        };
        let key = notation(&ks.key, ks.key_char.as_deref(), m.control, m.shift);
        if let Pane::Pdf(p) = &self.pane
            && self.keys.query.is_none()
            && p.update(cx, |p, cx| p.hint_key(&key, cx))
        {
            return cx.stop_propagation();
        }
        let cmd = match self.keys.feed(table, &key) {
            Parsed::Other => return,
            Parsed::Pending => None,
            Parsed::Cmd(c) => Some(c),
        };
        cx.stop_propagation();
        match (cmd, &self.pane) {
            (Some(Cmd::Reload), _) => self.reload(cx),
            (Some(Cmd::Toc), Pane::Pdf(_)) => cx.emit(OutlineAsked),
            (Some(c), Pane::Pdf(p)) => p.update(cx, |p, cx| p.command(&c, cx)),
            (Some(c), Pane::Image(p)) => p.update(cx, |p, cx| p.command(&c, cx)),
            (Some(c), Pane::Video(p)) => p.update(cx, |p, cx| p.command(&c, cx)),
            _ => {}
        }
        cx.notify();
    }

    /// The file shown (a picture's neighbour after `n`) and where the view is in it.
    fn place_and_label(&self, cx: &App) -> (PathBuf, String) {
        let at = |path: &Path, label: String| (path.to_path_buf(), label);
        match &self.pane {
            Pane::Pdf(p) => at(&self.source, p.read(cx).label()),
            Pane::Image(p) => at(p.read(cx).path(), p.read(cx).label()),
            Pane::Video(p) => at(p.read(cx).path(), p.read(cx).label()),
            Pane::None => at(&self.source, String::new()),
        }
    }
}

impl ViewerView {
    /// `path` as the header writes it: a kept remote file as its path there, then `· host`.
    fn named(&self, path: &Path) -> String {
        match &self.remote {
            Some((kept, host)) => match path.strip_prefix(kept) {
                Ok(rel) => format!("/{} · {host}", rel.display()),
                Err(_) => format!("{} · {host}", path.display()),
            },
            None => path.to_string_lossy().into_owned(),
        }
    }
}

impl Column for ViewerView {
    fn header(&self, cx: &App) -> Header {
        let (place, label) = self.place_and_label(cx);
        let label = self.error.clone().unwrap_or(label);
        let pending = self.keys.pending();
        let text = [pending, label]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>();
        Header {
            caps: Vec::new(),
            mode: "VIEW",
            place: self.named(&place),
            state: (!text.is_empty()).then(|| State {
                text: text.join(" "),
                tint: Tint::Plain,
            }),
            ..Header::default()
        }
    }
}

impl gpui::EventEmitter<ToAgent> for ViewerView {}
impl gpui::EventEmitter<SourcePosition> for ViewerView {}

/// `t` on a PDF: the shell opens the picker on its outline (the symbols scope).
pub struct OutlineAsked;

impl gpui::EventEmitter<OutlineAsked> for ViewerView {}

impl ViewerView {
    /// A PDF's outline as (title, depth); none for other files.
    pub fn outline(&self, cx: &App) -> Vec<(String, u32)> {
        let Pane::Pdf(p) = &self.pane else {
            return Vec::new();
        };
        let items = p.read(cx).outline().iter();
        items.map(|o| (o.title.clone(), o.depth)).collect()
    }

    /// Goes to outline entry `i`.
    pub fn outline_jump(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Pane::Pdf(p) = &self.pane {
            p.update(cx, |p, cx| p.command(&Cmd::Outline(i), cx));
        }
    }
}

impl Focusable for ViewerView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ViewerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        let root = div()
            .id("viewer")
            .key_context("Viewer")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .bg(theme.bg);
        let note = |text: String| {
            let line = div()
                .m_auto()
                .text_color(theme.text_3)
                .font_family(fonts::SANS);
            div()
                .size_full()
                .flex()
                .child(line.text_size(px(sz::REPLY_FONT())).child(text))
        };
        match (&self.pane, &self.error) {
            (_, Some(e)) if !matches!(self.pane, Pane::Pdf(_)) => root.child(note(e.clone())),
            (Pane::Pdf(p), _) => root.child(p.clone()),
            (Pane::Image(p), _) => root.child(p.clone()),
            (Pane::Video(p), _) => root.child(p.clone()),
            (Pane::None, _) => root,
        }
    }
}
