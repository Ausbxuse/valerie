//! The composer's gpui view: the reply card under a conversation, its keys, caret and send.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, Bounds, Context, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, Pixels,
    SharedString, StyledText, Subscription, Window, div, prelude::*, px,
};

use super::attach_menu::AtMenu;
use super::attachments::model::{Attachments, Draft};
use super::composer::{Action, Composer, Key};
use super::composer_buttons::send_button;
use super::tray::Tray;
use crate::fonts::SANS as FONT;
use crate::theme::{Theme, shadows, size as sz};
use crate::typing::{block_el, caret_el, draft_text, input_layer, run};

/// Enter (or the send button) with text or cards in the box: the message, which the box let
/// go of, the pictures to upload with it, and the draft to put back if the send fails.
pub struct Submit(pub String, pub Vec<std::sync::Arc<Vec<u8>>>, pub Draft);

/// Esc: the box lets go of the keyboard (the conversation takes it).
pub struct Leave;

/// The stop square, shown while the agent works and the box is empty, was clicked.
pub struct Stop;

pub struct ComposerView {
    pub composer: Composer,
    /// The caret's bounds as last painted: where the input method puts its candidates.
    pub(super) caret: Rc<Cell<Option<Bounds<Pixels>>>>,
    target: Option<String>,
    /// The agent's turn runs: an empty box offers the stop square.
    pub(super) working: bool,
    focus: FocusHandle,
    pub(super) card_w: Rc<Cell<f32>>,
    pub(super) menu: AtMenu,
    pub(super) tray: Tray,
    pub(super) chips: super::tray_el::chips::Chips,
    pub(super) model: Option<String>,
    pub(super) models: super::model_menu::ModelMenu,
    /// An earlier prompt being edited (`edit_fork`): the send goes in its place.
    pub(super) editing: Option<super::edit_fork::Editing>,
    /// Why the server refused the last edit, shown in the editing bar.
    pub(super) refused: Option<String>,
    pub(crate) attached: Attachments,
    /// The conversation's focus: while it has the keys (normal mode) the caret is a block.
    pub(super) thread: Option<FocusHandle>,
    pub(super) thread_subs: Vec<Subscription>,
    _subs: [Subscription; 3],
}

impl EventEmitter<Submit> for ComposerView {}
impl EventEmitter<Leave> for ComposerView {}
impl EventEmitter<Stop> for ComposerView {}

impl ComposerView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let _subs = [
            cx.on_focus(&focus, window, |_, _, cx| cx.notify()),
            cx.on_blur(&focus, window, |v, _, cx| {
                v.composer.cancel_preedit();
                cx.notify();
            }),
            cx.observe_window_activation(window, |_, _, cx| cx.notify()),
        ];
        ComposerView {
            composer: Composer::default(),
            caret: Rc::default(),
            target: None,
            models: Default::default(),
            working: false,
            focus,
            card_w: Rc::default(),
            menu: AtMenu::default(),
            tray: Tray::default(),
            chips: Default::default(),
            model: None,
            editing: None,
            refused: None,
            attached: Attachments::default(),
            thread: None,
            thread_subs: Vec::new(),
            _subs,
        }
    }

    /// The agent replies go to (the placeholder names it); None: nothing open, input off.
    pub fn set_target(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        if name.is_none() {
            self.composer.cancel_preedit();
        }
        self.target = name;
        cx.notify();
    }

    pub fn set_working(&mut self, working: bool, cx: &mut Context<Self>) {
        if self.working != working {
            self.working = working;
            cx.notify();
        }
    }

    /// Puts back a send that failed: its words and its cards.
    pub fn restore(&mut self, kept: Draft, cx: &mut Context<Self>) {
        if !kept.typed.is_empty() {
            self.composer.restore(kept.typed);
        }
        self.attached.restore(kept.items);
        cx.notify();
    }

    pub fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub(super) fn enabled(&self) -> bool {
        self.target.is_some()
    }

    pub(super) fn submit(&mut self, cx: &mut Context<Self>) {
        if self.enabled() && !(self.composer.is_empty() && self.attached.is_empty()) {
            let typed = self.composer.take();
            let kept = Draft {
                typed: typed.clone(),
                items: self.attached.items.clone(),
            };
            let (text, images) = self.attached.take(&typed);
            cx.emit(Submit(text, images, kept));
            cx.notify();
        }
    }

    /// Editing keys; printable ones fall through to the input handler (input.rs).
    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        crate::keys::log::note(|| "  composer".into());
        let m = &ev.keystroke.modifiers;
        let plain = !m.control && !m.alt && !m.platform;
        let key = &ev.keystroke.key;
        if self.model_key(key, m.control, cx) || self.menu_key(key, m.control, m.shift, cx) {
            cx.stop_propagation();
            return;
        }
        let clip;
        let key = match ev.keystroke.key.as_str() {
            "enter" if plain => Key::Enter { shift: m.shift },
            "backspace" if plain => Key::Backspace,
            "delete" if plain => Key::Delete,
            "left" if plain => Key::Left,
            "right" if plain => Key::Right,
            "up" if plain => Key::Up,
            "down" if plain => Key::Down,
            "home" if plain => Key::Home,
            "end" if plain => Key::End,
            "escape" => Key::Escape,
            "c" | "[" if m.control => Key::Escape,
            "w" if m.control => Key::DeleteWord,
            "u" if m.control => Key::DeleteLine,
            "v" if m.control => {
                clip = self.paste_attachments(cx);
                Key::Paste(clip.as_deref().unwrap_or(""))
            }
            _ => return,
        };
        cx.stop_propagation();
        if !self.enabled() {
            return;
        }
        if self.backspace_card(&key) {
            return cx.notify();
        }
        match self.composer.key(key) {
            Action::Send => self.submit(cx),
            Action::Leave if self.editing.is_some() => self.set_editing(None, cx),
            Action::Leave => {
                window.blur();
                cx.emit(Leave);
            }
            Action::Changed => cx.notify(),
            Action::None => {}
        }
    }

    /// Two rows (text over the button) once the text has a newline or wraps in one row.
    fn expanded(&self, shown: &str, window: &Window) -> bool {
        if shown.contains('\n') || !self.attached.is_empty() {
            return true;
        }
        let room =
            self.card_w.get() - 2.0 - sz::COMPOSER_PAD() * 2.0 - sz::SEND() - self.buttons_w();
        if shown.is_empty() || room <= 0.0 {
            return false;
        }
        let run = run(shown.len(), gpui::black(), None);
        window
            .text_system()
            .shape_text(
                SharedString::from(shown.to_string()),
                px(sz::COMPOSER_FONT()),
                &[run],
                Some(px(room)),
                None,
            )
            .is_ok_and(|lines| lines.iter().any(|l| !l.wrap_boundaries.is_empty()))
    }

    /// The text (or placeholder), the preedit underlined in it, and the caret painted over it.
    fn text_el(&self, t: &Theme, shown: String, window: &Window) -> AnyElement {
        let Some(name) = &self.target else {
            return div().h(px(sz::COMPOSER_LINE())).into_any_element();
        };
        let c = &self.composer;
        let pre = c.preedit().len();
        let (st, caret_at, under) = if shown.is_empty() {
            let ph = SharedString::from(format!("Reply to {name}"));
            let runs = vec![run(ph.len(), t.text_3, None)];
            (StyledText::new(ph.clone()).with_runs(runs), 0, ph)
        } else {
            (draft_text(c, t.text), c.cursor + pre, shown.into())
        };
        let layout = st.layout().clone();
        let ime_at = if pre > 0 { c.cursor } else { caret_at };
        let caret = match self.normal(window) {
            None => {
                caret_el(layout, caret_at, ime_at, t.accent, self.caret.clone()).into_any_element()
            }
            Some(hollow) => {
                let colours = (t.accent, t.composer);
                block_el(
                    layout,
                    under,
                    caret_at,
                    colours,
                    sz::COMPOSER_FONT(),
                    hollow,
                )
                .into_any_element()
            }
        };
        div().relative().child(st).child(caret).into_any_element()
    }
}

impl Render for ComposerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::current(window).conversation();
        let shown = self.composer.shown();
        let expanded = self.expanded(&shown, window);
        let text = div()
            .min_w_0()
            .text_size(px(sz::COMPOSER_FONT()))
            .line_height(px(sz::COMPOSER_LINE()))
            .children(self.cards_el(&t, cx))
            .child(self.text_el(&t, shown, window));
        let send = send_button(self, &t, cx);
        let (plus, pill) = (self.plus_el(&t, cx), self.pill_el(&t, cx));
        let tray = self.tray_el(&t, window, cx);
        let card_w = self.card_w.clone();
        let card = div()
            .relative()
            .flex()
            .rounded(px(sz::COMPOSER_RADIUS()))
            .bg(t.composer)
            .shadow(shadows(&t.composer_shadow))
            .border_1()
            .border_color(t.composer_ring)
            .occlude()
            .child(super::composer_layout::width_probe(card_w))
            .child(input_layer(self.focus.clone(), cx.entity()))
            .children(self.menu_el(&t, cx))
            .children(self.model_menu_el(&t, cx))
            .on_drop(cx.listener(|v, paths, _, cx| v.on_drop_files(paths, cx)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _, window, cx| {
                    if v.enabled() {
                        window.focus(&v.focus, cx);
                    }
                }),
            );
        let card = super::composer_layout::arrange(card, text, plus, pill, send, expanded);
        div()
            .w_full()
            .pt(px(sz::COMPOSER_TOP()))
            .pb(px(sz::COMPOSER_GAP_BELOW()))
            .font_family(FONT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .children(tray)
            .children(
                self.editing
                    .as_ref()
                    .map(|_| super::edit_fork::bar(&t, self.refused.as_deref())),
            )
            .child(super::composer_layout::grounded(card, &t))
    }
}
