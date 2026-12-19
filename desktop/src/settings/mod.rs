//! The settings sheet (`Ctrl-,`), iter-864's B2 sheet: a sidebar of pages and the page's rows;
//! every change is written to config.toml at once (crate::config, comments kept) and applies
//! live. Keys: j/k rows (on into the next page), Tab/J/K pages, h/l/Enter change, x default, `/` search,
//! g/G first and last, Esc closes; on Keys, Enter records a chord and `/` filters
//! for the row's action (written as `[keys]`), `.` searches by pressing a chord, Backspace frees.

mod controls;
mod draw;
mod input;
mod keyrows;
mod keys_page;
mod page;
pub mod pages;
mod row;
mod rows;
mod search;
mod sidebar;

use gpui::{App, Context, EventEmitter, FocusHandle, Focusable, ScrollHandle, Window};

use crate::config::{self, Value};
use crate::keys::bind;
use pages::{Page, Setting};
use search::Search;

pub enum SettingsEvent {
    Close,
}

/// What the next key press means on the Keys page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wait {
    None,
    Record,
    Search,
}

pub struct SettingsView {
    focus: FocusHandle,
    page: Page,
    /// The focused row among those on screen.
    row: usize,
    search: Search,
    scroll: ScrollHandle,
    /// Bring the focused row into view on the next frame.
    reveal: bool,
    wait: Wait,
    /// The Keys page's filter.
    keys: keyrows::Filter,
    /// The user's nvim and tmux chords, read as the sheet opened.
    ext: Vec<crate::keys::clash::External>,
}

impl EventEmitter<SettingsEvent> for SettingsView {}

/// Windows apply settings live: the glass surface and a redraw after each write.
pub fn live<T: 'static>(window: &Window, cx: &mut Context<T>) {
    cx.observe_global_in::<config::Config>(window, |_, window, cx| {
        window.set_background_appearance(crate::glass::mode().window_background());
        cx.notify();
    })
    .detach();
}

/// A row's value in force and whether the environment sets it (the row is then locked);
/// `None`: unset, the default.
fn value(s: &Setting) -> (Option<String>, bool) {
    match std::env::var(s.env).ok().filter(|v| !v.trim().is_empty()) {
        Some(v) => (Some(v), true),
        None => (config::raw(s.table, s.key), false),
    }
}

/// The file holds another value than the default.
fn changed(s: &Setting) -> bool {
    let (v, locked) = value(s);
    !locked && s.changed(v.as_deref())
}

/// A chord as `[keys]` spells it: `ctrl+shift+p`.
fn spell(b: &bind::Bound) -> String {
    let mods = [
        (b.ctrl, "ctrl+"),
        (b.alt, "alt+"),
        (b.shift, "shift+"),
        (b.platform, "super+"),
    ];
    let mut s: String = mods.iter().filter(|m| m.0).map(|m| m.1).collect();
    s.push_str(&b.key);
    s
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        SettingsView {
            focus,
            page: Page::Appearance,
            row: 0,
            search: Search::default(),
            scroll: ScrollHandle::new(),
            reveal: false,
            wait: Wait::None,
            keys: keyrows::Filter::default(),
            ext: crate::keys::clash::load(),
        }
    }

    /// Keys shows its own table (a search shows settings instead).
    fn on_keys(&self) -> bool {
        self.page == Page::Keys && !self.search.active()
    }

    fn rows(&self) -> usize {
        match self.on_keys() {
            true => self.key_rows().len(),
            false => self.flat().count(),
        }
    }

    /// The settings on screen, in order.
    fn flat(&self) -> impl Iterator<Item = &'static Setting> + use<> {
        let shown = self.search.shown(self.page);
        shown.into_iter().flat_map(|g| g.rows)
    }

    fn write(table: &str, key: &str, v: Value, cx: &mut App) {
        if let Err(why) = config::set(table, key, v, cx) {
            eprintln!("valerie: settings: {why}");
        }
    }

    /// The Keys page's rows as filtered now.
    fn key_rows(&self) -> Vec<keyrows::KeyRow> {
        keyrows::rows(&self.keys, &self.ext).0
    }

    /// The focused row's setting (none on Keys).
    fn setting(&self) -> Option<&'static Setting> {
        self.flat().nth(self.row)
    }

    /// h / l / Enter: the focused row's next value, written (a locked row stays).
    fn change(&mut self, by: isize, cx: &mut App) {
        if let Some(s) = self.setting() {
            let to = s.step(value(s).0.as_deref(), by);
            self.put(s, to, cx);
        }
    }

    fn put(&mut self, s: &Setting, to: String, cx: &mut App) {
        if value(s).1 {
            return;
        }
        let v = match s.control {
            pages::Control::Choice(_) => Value::Str(to),
            _ => Value::Raw(to),
        };
        Self::write(s.table, s.key, v, cx);
    }

    /// `x`: the focused row back to its default (an action: to its default chords).
    fn reset(&mut self, cx: &mut App) {
        if self.on_keys() {
            let rows = self.key_rows();
            let row = rows.get(self.row);
            let own = row.map_or(vec![], |r| keyrows::defaults(r.binding));
            for c in row.iter().flat_map(|r| &r.chords).chain(&own) {
                Self::write("keys", &spell(c), Value::Remove, cx);
            }
            return;
        }
        if let Some(s) = self.setting() {
            Self::write(s.table, s.key, Value::Remove, cx);
        }
    }

    /// The next key press is a chord to record or search for, whatever it is bound to.
    pub fn waits_for_chord(&self) -> bool {
        self.wait != Wait::None
    }

    /// The chord pressed while recording (bound to the row's action) or searching.
    fn chord(&mut self, ks: &gpui::Keystroke, cx: &mut App) {
        let wait = std::mem::replace(&mut self.wait, Wait::None);
        let mods = [
            "ctrl", "alt", "shift", "super", "control", "platform", "function",
        ];
        if ks.key == "escape" || mods.contains(&ks.key.as_str()) {
            self.wait = if mods.contains(&ks.key.as_str()) {
                wait
            } else {
                Wait::None
            };
            return;
        }
        let m = &ks.modifiers;
        let b = bind::Bound {
            key: ks.key.to_ascii_lowercase(),
            ctrl: m.control,
            alt: m.alt,
            shift: m.shift,
            platform: m.platform,
        };
        if wait == Wait::Search {
            (self.keys.found, self.row) = (Some(b), 0);
            return;
        }
        let rows = self.key_rows();
        if let Some(row) = rows.get(self.row) {
            Self::write("keys", &spell(&b), Value::Str(row.binding.name.into()), cx);
        }
    }

    /// Backspace: the row's action loses its chords (`"chord" = "none"`).
    fn free(&mut self, cx: &mut App) {
        let rows = self.key_rows();
        let Some(row) = rows.get(self.row) else {
            return;
        };
        for c in &row.chords {
            Self::write("keys", &spell(c), Value::Str("none".into()), cx);
        }
    }
}

impl Focusable for SettingsView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
