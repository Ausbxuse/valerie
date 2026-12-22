//! The column's keys: the address field's editing keys while it is open; else the browser's
//! chords (copy, paste, reload, zoom, the address), the vimium keys of `keys` while the page
//! has no text input focused, link hints while they show, and every other key to the page.

use browser_wire::{Cmd, KeyKind, vk};
use gpui::{ClipboardItem, Context, KeyDownEvent, Keystroke, Window};

use super::field::Field;
use super::keys::{CHORDS, Chord, Vim, chord_name, parent_url, zoom_step};
use super::marks::{Bookmarks, toggled_note};
use super::places::now_secs;
use super::scripts;
use super::view::BrowserView;
use crate::agents::composer::{Key, edit_key};
use crate::keys::local::find;

/// `j` / `k` in CSS px.
const LINE_STEP: i32 = 60;

impl BrowserView {
    pub(super) fn on_key(&mut self, ev: &KeyDownEvent, w: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let m = &ks.modifiers;
        if m.alt || m.platform {
            return; // the app's chords
        }
        if self.field.is_some() {
            return self.field_key(ks, w, cx);
        }
        cx.stop_propagation();
        if self.host.is_none() {
            if self.down.is_some() && ks.key == "r" {
                self.restart(w, cx);
            }
            return;
        }
        if self.chord(ks, cx) || self.page_key(ks, cx) {
            cx.notify();
        }
    }

    fn field_key(&mut self, ks: &Keystroke, w: &mut Window, cx: &mut Context<Self>) {
        if self.addr_key(ks, cx) {
            cx.stop_propagation();
            return cx.notify();
        }
        let (m, key) = (&ks.modifiers, ks.key.as_str());
        let k = match (m.control, key) {
            (false, "enter") => Key::Enter { shift: false },
            (false, "escape") | (true, "c") => Key::Escape,
            // Typed text comes through the input handler (field.rs).
            _ => match edit_key(key, m.control) {
                Some(k) => k,
                None => return,
            },
        };
        cx.stop_propagation();
        let Some(field) = self.field.as_mut() else {
            return;
        };
        let action = field.draft.key(k);
        self.field_action(action, w, cx);
        cx.notify();
    }

    /// The browser's Ctrl chords, in a text input too; true when `ks` was one.
    fn chord(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let (m, key) = (&ks.modifiers, ks.key.as_str());
        if m.control && m.shift && key != "c" {
            return false;
        }
        match find(CHORDS, &chord_name(key, m.control)) {
            Some(Chord::Copy) => self.js(scripts::selection_js("copy")),
            Some(Chord::Paste) if self.tab.editable => {
                if let Some(text) = cx.read_from_clipboard().and_then(|c| c.text()) {
                    self.send(Cmd::Commit {
                        id: self.tab.id,
                        text,
                    });
                }
            }
            Some(Chord::Reload) => self.send(Cmd::Reload { id: self.tab.id }),
            Some(Chord::Address) => self.open_field(Field::address(&self.tab.url, false)),
            Some(Chord::NewTab) => self.open_field(Field::address("", true)),
            Some(Chord::Bookmark) => self.toggle_bookmark(cx),
            Some(Chord::Zoom) => match zoom_step(self.zoom, key, self.default_zoom) {
                Some(z) => self.zoom = z,
                None => return false,
            },
            Some(Chord::Paste) | None => return false,
        }
        true
    }

    /// True when the key changed something the column itself draws. For one that only the page
    /// acts on, a frame here would show nothing new, and the page's own, a few ms behind, would
    /// wait until that one had reached the screen.
    fn page_key(&mut self, ks: &Keystroke, cx: &mut Context<Self>) -> bool {
        let typed = ks
            .key_char
            .as_deref()
            .filter(|c| !c.is_empty() && !c.chars().any(char::is_control));
        if self.hints {
            match (ks.key.as_str(), typed) {
                ("escape", _) => self.end_hints(),
                (_, Some(s)) => {
                    let c = s.chars().next().unwrap_or(' ');
                    self.js(scripts::hints_key_js(c));
                }
                _ => {}
            }
            return true;
        }
        if self.tab.editable {
            self.send_key(ks);
            if ks.key == "escape" {
                // vimium: Esc leaves the text input, so the keys are ours again at once
                self.js(scripts::BLUR_JS.into());
                self.tab.editable = false;
                return true;
            }
            return false;
        }
        let v = self.vim.feed(typed, ks.modifiers.control);
        let page_only = matches!(
            v,
            Vim::Pass | Vim::Lines(_) | Vim::Columns(_) | Vim::Half(_) | Vim::Top | Vim::Bottom
        );
        self.vim_key(v, ks, cx);
        !page_only
    }

    fn vim_key(&mut self, v: Vim, ks: &Keystroke, cx: &mut Context<Self>) {
        let half = self.tab.sent.get().map_or(300, |(_, h, _)| h as i32 / 2);
        match v {
            Vim::Pass if ks.key == "escape" => {}
            Vim::Pass => self.send_key(ks),
            Vim::Pending | Vim::Nothing => {}
            Vim::Lines(n) => self.scroll(0, -n * LINE_STEP),
            Vim::Columns(n) => self.scroll(-n * LINE_STEP, 0),
            Vim::Half(n) => self.scroll(0, -n * half),
            Vim::Top => self.tap(0x24),    // Home
            Vim::Bottom => self.tap(0x23), // End
            Vim::Back => self.send(Cmd::Back { id: self.tab.id }),
            Vim::Forward => self.send(Cmd::Forward { id: self.tab.id }),
            Vim::Reload => self.send(Cmd::Reload { id: self.tab.id }),
            Vim::Open { new } => self.open_field(Field::address("", new)),
            Vim::EditUrl { new } => self.open_field(Field::address(&self.tab.url, new)),
            Vim::CopyUrl => {
                crate::clip::write(ClipboardItem::new_string(self.tab.url.clone()), cx);
                self.note.say(format!("copied {}", self.tab.url));
            }
            Vim::Hints { new } => self.show_hints(new),
            Vim::Find => self.open_field(Field::find()),
            Vim::FindNext { forward } => self.find(forward, true),
            Vim::TabNext | Vim::TabPrev | Vim::TabGo(_) => self.tab_key(v, cx),
            Vim::TabClose | Vim::TabReopen => self.tab_key(v, cx),
            Vim::FocusInput => self.js(scripts::focus_input_js()),
            Vim::Context => self.js(scripts::selection_js("ga")),
            Vim::Player => self.js(scripts::video_js()),
            Vim::Up => {
                if let Some(url) = parent_url(&self.tab.url) {
                    self.tab.url = url.clone();
                    self.send(Cmd::Navigate {
                        id: self.tab.id,
                        url,
                    });
                }
            }
        }
    }

    /// `Ctrl-d`: the page bookmarked, or its bookmark removed; the note says which.
    fn toggle_bookmark(&mut self, cx: &mut Context<Self>) {
        let (url, title) = (&self.tab.url, &self.tab.title);
        let on = Bookmarks::get(cx).toggle(url, title, now_secs());
        self.note.say(toggled_note(on, url, title));
    }

    pub(super) fn show_hints(&mut self, new: bool) {
        self.hints = true;
        self.js(scripts::hints_js(new));
    }

    pub(super) fn end_hints(&mut self) {
        if self.hints {
            self.js(scripts::HINTS_CLEAR_JS.into());
        }
        self.hints = false;
    }

    pub(super) fn open_field(&mut self, field: Field) {
        self.vim.reset();
        self.end_hints();
        self.field = Some(field);
    }

    fn js(&self, code: String) {
        self.send(Cmd::Js {
            id: self.tab.id,
            code,
        });
    }

    fn scroll(&self, dx: i32, dy: i32) {
        let (x, y) = self
            .tab
            .sent
            .get()
            .map_or((100, 100), |(w, h, _)| (w as i32 / 2, h as i32 / 2));
        let (id, mods) = (self.tab.id, 0);
        self.send(Cmd::Wheel {
            id,
            x,
            y,
            dx,
            dy,
            mods,
        });
    }

    fn tap(&self, code: i32) {
        for kind in [KeyKind::Down, KeyKind::Up] {
            let (id, ch, mods) = (self.tab.id, 0, 0);
            self.send(Cmd::Key {
                id,
                kind,
                code,
                ch,
                mods,
            });
        }
    }

    /// A key as the page should see it: down, the character it types, up.
    fn send_key(&self, ks: &Keystroke) {
        let m = &ks.modifiers;
        let mods = super::input::wire_mods(m);
        let text = ks
            .key_char
            .as_deref()
            .filter(|c| !c.is_empty() && !c.chars().any(char::is_control) && !m.control);
        let special: Option<u16> = match ks.key.as_str() {
            "enter" => Some(13),
            "backspace" => Some(8),
            "tab" => Some(9),
            "escape" => Some(27),
            _ => None,
        };
        let Some(code) = vk(&ks.key).or_else(|| text.and_then(vk)) else {
            // a character with no key of its own (é from a dead key, emoji): as text
            if let Some(text) = text {
                self.send(Cmd::Commit {
                    id: self.tab.id,
                    text: text.into(),
                });
            }
            return;
        };
        let units: Vec<u16> = text.map(|s| s.encode_utf16().collect()).unwrap_or_default();
        let ch = units.first().copied().or(special).unwrap_or(0);
        let id = self.tab.id;
        self.send(Cmd::Key {
            id,
            kind: KeyKind::Down,
            code,
            ch,
            mods,
        });
        if units.len() == 1 || (units.is_empty() && special.is_some() && ks.key != "escape") {
            self.send(Cmd::Key {
                id,
                kind: KeyKind::Char,
                code,
                ch,
                mods,
            });
        } else if units.len() > 1 {
            let text = text.unwrap_or_default().into();
            self.send(Cmd::Commit { id, text });
        }
        self.send(Cmd::Key {
            id,
            kind: KeyKind::Up,
            code,
            ch,
            mods,
        });
    }
}
