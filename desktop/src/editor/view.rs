//! An editor column: the user's nvim on a file, its grid drawn on the column's page (or a note rendered while nvim is in normal mode) under nvim's native chrome (chrome.rs); keys, input methods, paste, mouse and wheel go to nvim, which is fitted to the column and redrawn when it flushes.

use std::path::{Path, PathBuf};
use std::{cell::Cell, rc::Rc};

use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, Hsla, Pixels, ScrollHandle, Subscription, Task,
    Window, div, prelude::*,
};

use super::down::Down;
use super::notes::{Ask, Buffer, Notes};
use super::paint;
use super::redraw::Screen;
use super::respawn::Supervisor;
use super::rpc::In;
use super::session::{Session, launch_args};
use crate::theme::Theme;

type SplitNote = (ScrollHandle, super::caret_input::RichCaret);

/// `q` on the down screen: the column can close.
pub struct Exited;

pub struct EditorView {
    pub(super) session: Option<Session>,
    pub(crate) screen: Screen,
    pub(super) notes: Notes,
    pub(super) focus: FocusHandle,
    pub(super) cell_w: f32,
    /// The input method's text being composed.
    pub(super) preedit: String,
    /// Wheel lines not yet sent (a touchpad sends fractions).
    pub(super) wheel: f32,
    /// Where the grid's top-left cell was last painted.
    pub(super) origin: Rc<Cell<gpui::Point<Pixels>>>,
    /// The page's height as last laid out, for the scrollbar.
    pub(super) page_h: f32,
    pub(super) preview: ScrollHandle,
    /// The other split windows' rich notes: their scroll and what is kept of them, by grid.
    pub(super) split_notes: std::cell::RefCell<std::collections::HashMap<u64, SplitNote>>,
    pub(super) caret: super::caret_input::RichCaret,
    /// The shown message's one-shot expiry, and which message it is for.
    pub(super) linger: (u64, Task<()>),
    /// The machine nvim runs on, when not this one (a remote window's files are there).
    pub host: Option<String>,
    /// nvim's folder, and the file it was opened on (a respawn with nothing listed opens it).
    pub(super) cwd: PathBuf,
    pub(super) first: Vec<String>,
    /// The app's light or dark and its rule colour, for a new nvim.
    pub(super) look: (bool, Hsla),
    /// Why nvim is down (the screen shown instead of the grid).
    pub(super) down: Option<Down>,
    pub(super) supervisor: Supervisor,
    /// The cursor's byte column in the shown buffer (1-based), for a respawn.
    pub(super) col: usize,
    /// The scrollbar's thumb while held.
    pub(super) drag: super::bar_view::Drag,
    /// The smear cursor and a held key.
    pub(super) motion: super::cursor_motion::Motion,
    pub(super) hover: super::decor_card::DiagHover,
    pub(crate) repo: super::repo::Repo,
    pub(super) file: super::facts::OnDisk,
    pub(super) _reader: Task<()>,
    _subs: [Subscription; 3],
}

/// nvim wrote this file (a viewer of it reloads).
pub struct Wrote(pub String);

impl EventEmitter<Exited> for EditorView {}
impl EventEmitter<Wrote> for EditorView {}

impl Focusable for EditorView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EditorView {
    /// The user's nvim on `path`, in `cwd` (else the file's folder), on `host` when
    /// given, at `line` (nvim's own `-c`: a call sent now would run before the file is loaded).
    pub fn open(
        path: &Path,
        line: Option<u32>,
        (host, cwd): (Option<String>, Option<&Path>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // a file in a folder that is gone: the nearest one there is
        let mut up = path.ancestors().skip(1);
        let near = || up.find(|p| host.is_some() || p.is_dir());
        let cwd = cwd.or_else(near).unwrap_or(Path::new("/"));
        let name = path.to_string_lossy().into_owned();
        let mut notes = Notes::default();
        let text = host.is_none().then(|| std::fs::read_to_string(path).ok());
        notes.seed(&name, text.flatten());
        Self::start((vec![name], notes), line, (host, cwd), window, cx)
    }

    /// The user's nvim without a file, in `cwd` (`nvim` typed alone).
    pub fn blank(cwd: &Path, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::start(Default::default(), None, (None, cwd), window, cx)
    }

    fn start(
        (first, notes): (Vec<String>, Notes),
        line: Option<u32>,
        (host, cwd): (Option<String>, &Path),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let [focused, blurred] = crate::typed::focus_redraws(&focus, window, cx);
        let _subs = [
            focused,
            blurred,
            cx.observe_window_appearance(window, |v, window, _| {
                let theme = Theme::current(window);
                v.look = (theme.dark, theme.line);
                if let Some(s) = &v.session {
                    s.background(theme.dark);
                    s.separator(theme.line);
                }
            }),
        ];
        let theme = Theme::current(window);
        let mut view = EditorView {
            session: None,
            screen: Screen::default(),
            notes,
            focus,
            cell_w: paint::cell_width(window),
            preedit: String::new(),
            wheel: 0.0,
            origin: Rc::default(),
            page_h: 0.0,
            preview: ScrollHandle::new(),
            split_notes: Default::default(),
            caret: Default::default(),
            linger: (0, Task::ready(())),
            host,
            cwd: cwd.to_path_buf(),
            first: first.clone(),
            look: (theme.dark, theme.line),
            down: None,
            supervisor: Supervisor::default(),
            col: 0,
            drag: Default::default(),
            motion: Default::default(),
            hover: Default::default(),
            repo: Default::default(),
            file: Default::default(),
            _reader: Task::ready(()),
            _subs,
        };
        let at = line.map(|l| format!("silent! call cursor({l}, 1) | normal! zz"));
        let local = view.host.is_none() && !first.is_empty();
        if !(local && view.take_spare(&first, line, cx)) {
            view.spawn(&launch_args(&first, at.as_slice()), cx);
        }
        view
    }

    /// Opens another file in this nvim, as a buffer of its own; at `line` (1-based) when given.
    pub fn open_file(&self, path: &Path, line: Option<u32>) {
        if let Some(s) = &self.session {
            s.open(path, line);
        }
    }

    /// nvim's mode as the header's word (NORM, INSR, VISL, VLIN, CMND…).
    pub fn mode_word(&self) -> &'static str {
        match (self.screen.mode_word(), self.notes.mode.as_str()) {
            ("VISL", "V") => "VLIN",
            ("VISL", "\u{16}") => "VBLK",
            (word, _) => word,
        }
    }

    /// The header's capsules: line:col (a note's words) and the language.
    pub fn caps(&self) -> Vec<String> {
        let n = &self.notes;
        super::caps::caps(&n.filetype, (n.line.0, n.vcol), n.words())
    }

    /// The shown buffer's errors and warnings.
    pub fn tally(&self) -> [usize; 2] {
        let diags = &self.notes.decor.diags;
        [1, 2].map(|sev| diags.iter().filter(|d| d.sev == sev).count())
    }

    /// nvim's listed buffers (the column's tabs) and the one shown.
    pub fn buffers(&self) -> (&[Buffer], i64) {
        (&self.notes.buffers, self.notes.current)
    }

    /// Keys to nvim, in its `nvim_input` notation.
    pub fn send(&self, keys: &str) {
        if let Some(s) = &self.session {
            s.nvim.input(keys);
        }
    }

    pub(super) fn take(&mut self, batch: Vec<In>, cx: &mut Context<Self>) {
        let mut changed = false;
        for msg in batch {
            match msg {
                In::Notify(method, args) if method == "redraw" => {
                    if self.screen.apply(&args) {
                        self.motion.flushed(&mut self.screen);
                        changed = true;
                    }
                }
                In::Notify(method, args) if method == "valerie_wrote" => {
                    let path = args.first().and_then(|v| v.as_str()).unwrap_or_default();
                    cx.emit(Wrote(path.to_owned()));
                    (self.repo.stale, self.file.stale) = (true, true);
                }
                In::Notify(method, args) if method == "valerie_play" => {
                    let path = args.first().and_then(|v| v.as_str()).unwrap_or_default();
                    crate::agents::prose_el::play(std::path::Path::new(path));
                    changed = true;
                }
                In::Notify(method, args) => {
                    self.screen.ext.cmp.notify(&method, &args);
                    self.note_cursor(&method, &args);
                    let ask = self.notes.notify(&method, &args);
                    if let (Some(Ask::Attach(buf)), Some(s)) = (ask, &self.session) {
                        s.attach(buf);
                    }
                    if method == "valerie_yank" {
                        self.flash_yank(cx);
                    }
                    changed = true;
                }
                In::Request(id, method, args) => {
                    let answer = super::clip::answer(&method, &args, cx);
                    if let Some(s) = &self.session {
                        s.nvim.respond(id, answer);
                    }
                }
                In::Exited => self.exited(cx),
            }
        }
        if changed {
            self.expire_message(cx);
            self.follow_repo(cx);
            self.follow_file(cx);
            cx.notify();
        }
    }
}

impl Render for EditorView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        let page = div()
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .key_context("Editor")
            .on_key_down(cx.listener(Self::on_key))
            .on_key_up(cx.listener(|v, _: &gpui::KeyUpEvent, _, _| v.motion.release()));
        if let Some(down) = &self.down {
            return down.render(page, &theme).into_any_element();
        }
        let focused = self.focus.is_focused(window) && window.is_window_active();
        let input = crate::typing::input_layer(self.focus.clone(), cx.entity());
        if let Some((lines, live)) = self.rich_note() {
            let page = self.rich_page(page, (lines, &live), window, &theme, cx);
            let place = self.rich_place();
            let chrome = super::chrome::layers(&self.screen, &theme, self.cell_w, place);
            return page.children(chrome).child(input).into_any_element();
        }
        self.move_cursor(focused, window);
        let place = (self.left_pad(), self.right_pad(), self.page_h, None);
        let chrome = super::chrome::layers(&self.screen, &theme, self.cell_w, place);
        let grid = self.grid(window, &theme, cx);
        let bars = self.bars(&theme, cx);
        let [under, over] = self
            .gutter_layers(&theme)
            .map_or([None, None], |l| l.map(Some));
        let page = page
            .children(under)
            .child(grid)
            .children(over)
            .children(bars)
            .children(chrome)
            .child(input);
        let page = self.diag_layer(page, &theme, cx);
        super::input::mouse(page, cx).into_any_element()
    }
}
