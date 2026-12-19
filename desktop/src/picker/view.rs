//! The picker's gpui view: go to anything (Alt-p) and the command palette (Ctrl-Shift-p, the
//! same sheet with `>` typed). Takes the shell's rows, adds the actions and the files, takes
//! the keys, and emits the row picked.

use std::collections::HashSet;
use std::path::PathBuf;

use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton, MouseDownEvent,
    Window, div, prelude::*, px,
};

use super::arrive::Lists;
use super::item::{Go, Item, Kind};
use super::state::{Key, Out, Picker};
use super::winfield::{self, Field};
use super::{actions, recent_files, rows, sheet, view_git, view_grep, view_nvim, view_past};
use crate::fonts;
use crate::theme::{Theme, size};

pub use super::mode::{Mode, PickerEvent};

pub struct PickerView {
    pub(super) state: Picker,
    focus: FocusHandle,
    pub(super) side: view_past::Side,
    pub(super) file: super::file_preview::Side,
    pub(super) grep: view_grep::Grep,
    pub(super) git: view_git::Git,
    pub(super) nvim: view_nvim::Nvim,
    field: Option<Field>,
    pub(super) lists: Lists,
}

impl EventEmitter<PickerEvent> for PickerView {}

impl PickerView {
    /// The sheet over `items` (the shell's columns and agents, in its order), then `recent` (the
    /// files picked lately, `recent_files::recent_in`), the actions, every file under `roots` as the
    /// walk finds them, and the past sessions.
    pub fn new(
        items: Vec<Item>,
        roots: Vec<PathBuf>,
        recent: Vec<Item>,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let file = |it: &Item| match &it.go {
            Go::File(p) => Some(p.clone()),
            _ => None,
        };
        let skip: HashSet<PathBuf> = recent.iter().filter_map(file).collect();
        let mut all = items;
        all.extend(recent);
        all.extend(actions::items());
        let query = match mode {
            Mode::Anything => String::new(),
            Mode::Palette => Kind::Action.prefix().to_string(),
            Mode::Hosts => Kind::Host.prefix().to_string(),
            Mode::Agents => Kind::Agent.prefix().to_string(),
            Mode::Files | Mode::Recent | Mode::Media => Kind::File.prefix().to_string(),
            Mode::Grep => Kind::Grep.prefix().to_string(),
            Mode::Field(_) => String::new(),
            Mode::Scope(k) => k.prefix().to_string(),
        };
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut view = PickerView {
            state: Picker::new(all, &query),
            focus,
            side: view_past::Side::default(),
            file: Default::default(),
            grep: view_grep::Grep::default(),
            git: view_git::Git::default(),
            nvim: view_nvim::Nvim::default(),
            field: None,
            lists: Lists::at_hand(cx),
        };
        view.fetch(roots, skip, mode == Mode::Media, cx);
        view
    }

    /// The sheet as one of the window's fields: only `items`, the query `query` (rename's
    /// selected, so typing replaces the name).
    pub fn field(
        field: Field,
        items: Vec<Item>,
        query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut state = Picker::new(items, query);
        state.all = field == Field::Rename && !query.is_empty();
        PickerView {
            state,
            focus,
            side: view_past::Side::default(),
            file: Default::default(),
            grep: view_grep::Grep::default(),
            git: view_git::Git::default(),
            nvim: view_nvim::Nvim::default(),
            field: Some(field),
            lists: Lists::at_hand(cx),
        }
    }

    /// Enter and Tab in a field; false: the key is the sheet's as usual.
    fn field_key(&mut self, key: &Key, cx: &mut Context<Self>) -> bool {
        let Some(field) = self.field.filter(|_| !key.ctrl && !key.alt) else {
            return false;
        };
        let home = std::env::var("HOME").unwrap_or_default();
        match key.key {
            "enter" => {
                if let Some(item) = winfield::enter(field, &self.state, &home) {
                    cx.emit(PickerEvent::Picked(item));
                }
            }
            "tab" => {
                if let Some(q) = winfield::tab(&self.state) {
                    let at = q.len();
                    self.state.set_query(q, at);
                    cx.notify();
                }
            }
            _ => return false,
        }
        true
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.platform {
            return;
        }
        cx.stop_propagation();
        let key = Key {
            key: if k.key == "tab" && k.modifiers.shift {
                "backtab"
            } else {
                &k.key
            },
            text: k.key_char.as_deref(),
            ctrl: k.modifiers.control,
            alt: k.modifiers.alt,
        };
        if key.key == "f4" && self.field.is_none() {
            self.file.hidden = !self.file.hidden;
            cx.notify();
            return;
        }
        if self.field_key(&key, cx) {
            return;
        }
        match self.state.key(key) {
            Out::Stay => {
                self.follow_grep(cx);
                self.follow_git(cx);
                self.follow_past(cx);
                self.follow_nvim(cx);
                cx.notify();
            }
            Out::Quickfix(rows) => cx.emit(PickerEvent::Quickfix(rows)),
            Out::Pick(item) => self.pick(item, cx),
            Out::Close => cx.emit(PickerEvent::Dismiss),
        }
    }

    /// Keys typed while the editor handed the keyboard over (keytrans() notation), as typed here.
    pub fn feed(&mut self, keys: &[String], cx: &mut Context<Self>) {
        for k in keys {
            let Some((key, text)) = crate::editor::asks::key(k) else {
                continue;
            };
            let key = Key {
                key,
                text,
                ctrl: false,
                alt: false,
            };
            match self.state.key(key) {
                Out::Stay => {}
                Out::Quickfix(rows) => return cx.emit(PickerEvent::Quickfix(rows)),
                Out::Pick(item) => return self.pick(item, cx),
                Out::Close => return cx.emit(PickerEvent::Dismiss),
            }
        }
        self.follow_grep(cx);
        self.follow_git(cx);
        self.follow_nvim(cx);
        cx.notify();
    }

    /// The scope it opened on has its rows asked for, as a typed one's are.
    pub fn follow_scope(&mut self, cx: &mut Context<Self>) {
        self.follow_git(cx);
        self.follow_nvim(cx);
    }

    fn pick(&mut self, item: Item, cx: &mut Context<Self>) {
        if self.pick_git(&item, cx) {
            return;
        }
        match &item.go {
            Go::File(path) => recent_files::remember(path),
            Go::Emoji(e) => super::emoji::remember(e),
            _ => {}
        }
        cx.emit(PickerEvent::Picked(item));
    }

    fn layout(
        &mut self,
        area_w: f32,
        area_h: f32,
        wide: bool,
        cx: &mut Context<Self>,
    ) -> (f32, bool, bool) {
        let (w, rows) = match wide {
            true => sheet::fit_wide(area_w, area_h),
            false => {
                let w = sheet::fit(area_w, area_h, 1, 1).0;
                let legend = sheet::legend_lines(self.state.scope(), w);
                sheet::fit(area_w, area_h, usize::MAX, legend)
            }
        };
        // a sheet is as tall as its kind's rows (the filtered-out ones too, so typing never
        // shrinks it); with previews, or its rows still to come, it keeps the room
        self.state.set_rows(rows);
        let (waits, hidden) = self.waits(cx);
        let full = waits || self.state.scope().is_some_and(Kind::previewed);
        if !wide && !full {
            self.state.set_rows(rows.min(self.state.ranked.total));
        }
        (w, waits, hidden)
    }

    fn side_panel(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Option<gpui::Div> {
        if self.file.hidden || self.field.is_some() {
            None
        } else {
            self.preview(theme)
                .or_else(|| self.git_preview(theme))
                .or_else(|| self.nvim_preview(theme))
                .or_else(|| self.file_preview(theme, cx))
        }
    }

    /// A click on the `n`th row shown selects it; a double click picks it.
    fn on_row(&mut self, n: usize, ev: &MouseDownEvent, cx: &mut Context<Self>) {
        self.state.click(n);
        match (ev.click_count >= 2, self.state.selected().cloned()) {
            (true, Some(item)) => self.pick(item, cx),
            _ => {
                self.follow_git(cx);
                self.follow_past(cx);
                cx.notify();
            }
        }
    }
}

impl Focusable for PickerView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for PickerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        let vp = window.viewport_size();
        let (area_w, area_h) = (vp.width / px(1.0), vp.height / px(1.0) - size::BAR_H());
        let preview = self.side_panel(&theme, cx);
        let (w, waits, hidden) = self.layout(area_w, area_h, preview.is_some(), cx);
        let shown = rows::rows(&self.state, &theme);
        let rows = shown.into_iter().enumerate().map(|(n, row)| {
            row.id(("pick-row", n)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |v, ev: &MouseDownEvent, _, cx| v.on_row(v.state.top + n, ev, cx)),
            )
        });
        // iter-864's sheet keeps its height while the query narrows (no matches included)
        let tall = self.state.rows as f32 * size::PICK_ROW() + 2.0 * size::PICK_LIST_PAD();
        let list = div()
            .flex()
            .flex_col()
            .when(self.field.is_none() && preview.is_none(), |d| d.h(px(tall)))
            .py(px(size::PICK_LIST_PAD()))
            .children(rows)
            .children(rows::empty(&self.state, &theme).filter(|_| self.field.is_none() && !waits));
        let list = match preview {
            Some(side) => sheet::beside(list, side, w, self.state.rows),
            None => list,
        };
        // a rename is its one-line prompt: no list to show
        let alone = self.field == Some(Field::Rename);
        let body = sheet::surface(&theme);
        #[cfg(feature = "live")]
        let body = crate::live::mark(body, || "picker".into());
        let body = body
            .w(px(w))
            .when(hidden, |d| d.opacity(0.0))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(PickerEvent::Dismiss)))
            .font_family(fonts::MONO)
            .child(sheet::prompt(
                &self.state,
                (self.field.map(Field::word), alone),
                &theme,
            ))
            .when(!alone, |d| d.child(list))
            .children((self.field.is_none()).then(|| sheet::legend(self.state.scope(), &theme)));
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(body)
    }
}
