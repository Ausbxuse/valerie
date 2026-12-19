//! The terminal's own key modes before keys reach tmux: the C-f prefix (`[` copy mode, `f` hints, the window keys: split, close, move), Alt-[ and PageUp into copy mode, and their hint labels on the column (the mode word and copy status are the header's).

use std::path::Path;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, Div, EventEmitter, FontWeight, Window, div, prelude::*, px};

use super::copy::{self, Copy};
use super::hints::{self, Hints, Target};
use super::keymap::{self, Live, Prefix};
use super::keys::Key;
use super::prefix::Bound;
use super::view::TermView;
use crate::files::view::OpenFile;
use crate::fonts::MONO;
use crate::theme::{Theme, size as sz};

/// A prefix key that is the window's (`C-f %`: a new terminal column), for the shell to run.
pub struct WindowKey(pub crate::shell::keymap::Action);

impl EventEmitter<WindowKey> for TermView {}

/// Alt-y: the pane's last command and what it printed, for the window's agent.
pub struct SendLast {
    pub cmd: String,
    pub output: String,
}

impl EventEmitter<SendLast> for TermView {}

/// How long the armed prefix waits for its key (iter-864's `prefix::TIMEOUT`).
pub const PREFIX_TIMEOUT: Duration = Duration::from_millis(1000);

/// Which mode has the keyboard.
#[derive(Default)]
pub enum Mode {
    #[default]
    Live,
    /// C-f was pressed (when): the next key within `PREFIX_TIMEOUT` is the prefix's.
    Prefix(Instant),
    Copy(Copy),
    Hints(Hints),
    /// `prefix :`: a tmux command being typed.
    Prompt(String),
}

impl TermView {
    /// Takes `k` if a mode wants it; false: it goes to tmux.
    pub(super) fn mode_key(
        &mut self,
        k: &Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Mode::Prefix(at) = self.mode
            && at.elapsed() >= PREFIX_TIMEOUT
        {
            self.mode = Mode::Live;
        }
        match std::mem::take(&mut self.mode) {
            Mode::Copy(mut c) => match c.key(&mut self.screen.term, k) {
                copy::Step::Stay => self.mode = Mode::Copy(c),
                copy::Step::Exit => Copy::leave(&mut self.screen.term),
                copy::Step::Yank(text) => {
                    Copy::leave(&mut self.screen.term);
                    crate::clip::write(gpui::ClipboardItem::new_string(text), cx);
                }
            },
            Mode::Hints(h) => self.hint_key(h, k, window, cx),
            Mode::Prompt(text) => self.prompt_key(text, k, cx),
            Mode::Prefix(_) => match keymap::prefix(k) {
                Some(Bound::Act(p)) => self.prefix_act(p, cx),
                Some(Bound::Tmux(cmd)) => self.run_command(cmd, cx),
                None => {
                    self.send_prefix(cx);
                    return false;
                }
            },
            Mode::Live => match keymap::live(k, self.screen.alt_screen()) {
                Some(Live::Prefix) => self.arm(cx),
                Some(Live::Copy(page_up)) => self.copy_mode(page_up),
                Some(Live::Window(a)) => cx.emit(WindowKey(a)),
                Some(Live::SendLast) => self.send_last(cx),
                None => return false,
            },
        }
        cx.notify();
        true
    }

    /// Arms the prefix; unless a key or a re-arm came first, it disarms after `PREFIX_TIMEOUT`
    /// (the header's PRFX goes back to TERM).
    fn arm(&mut self, cx: &mut Context<Self>) {
        let at = Instant::now();
        self.mode = Mode::Prefix(at);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREFIX_TIMEOUT).await;
            this.update(cx, |this, cx| {
                if matches!(this.mode, Mode::Prefix(t) if t == at) {
                    this.mode = Mode::Live;
                    cx.notify();
                }
            })
        })
        .detach();
    }

    /// When the prefix was armed, while it is (the header's countdown under PRFX).
    pub fn armed(&self) -> Option<Instant> {
        match self.mode {
            Mode::Prefix(at) => Some(at),
            _ => None,
        }
    }

    fn prefix_act(&mut self, p: Prefix, cx: &mut Context<Self>) {
        match p {
            Prefix::Copy => self.copy_mode(false),
            Prefix::Hints => self.hints(cx),
            Prefix::PassThrough => self.send_prefix(cx),
            Prefix::Prompt => self.mode = Mode::Prompt(String::new()),
            Prefix::SendLast => self.send_last(cx),
            Prefix::Window(a) => cx.emit(WindowKey(a)),
        }
    }

    /// The prefix key itself to the program (tmux's `send-prefix`).
    fn send_prefix(&mut self, cx: &mut Context<Self>) {
        let line = format!("send-keys {}", super::prefix::config().tmux);
        self.type_lines(vec![line], cx);
    }

    fn copy_mode(&mut self, page_up: bool) {
        self.screen.clear_selection();
        self.mode = Mode::Copy(Copy::enter(&mut self.screen.term, page_up));
    }

    /// Labels the screen's URLs and existing paths; a remote pane's paths are checked on its
    /// host in one batch, off the UI thread, the labels coming when it answers.
    fn hints(&mut self, cx: &mut Context<Self>) {
        let spans = hints::spans(&self.screen.term, Path::new(&self.here().1));
        let paths = hints::paths(&spans);
        let Some(host) = self.host().map(str::to_string) else {
            let exists: Vec<bool> = paths.iter().map(|p| p.exists()).collect();
            return self.show_hints(hints::label(spans, &exists));
        };
        let asked = cx.background_spawn(async move { super::remote::exist_on(&host, &paths) });
        cx.spawn(async move |this, cx| {
            let exists = asked.await;
            let _ = this.update(cx, |this, cx| {
                if matches!(this.mode, Mode::Live) {
                    this.show_hints(hints::label(spans, &exists));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn show_hints(&mut self, h: Hints) {
        if !h.items.is_empty() {
            self.mode = Mode::Hints(h);
        }
    }

    fn hint_key(&mut self, mut h: Hints, k: &Key, window: &mut Window, cx: &mut Context<Self>) {
        let letter = k.text.as_deref().and_then(|t| t.chars().next());
        let step = match k.key.as_str() {
            "escape" => hints::Step::Exit,
            "backspace" => h.key(None),
            _ if k.mods.ctrl || k.mods.alt => hints::Step::Exit,
            _ => match letter.filter(|c| c.is_alphabetic()) {
                Some(c) => h.key(Some(c)),
                None => hints::Step::Stay,
            },
        };
        match step {
            hints::Step::Stay => self.mode = Mode::Hints(h),
            hints::Step::Exit => {}
            hints::Step::Open(Target::Url(url)) => crate::browser::links::open(&url, window, cx),
            hints::Step::Open(Target::Path(p, line)) => cx.emit(OpenFile(p, line)),
        }
    }

    /// The hint labels over the grid.
    pub(super) fn mode_layer(&self, theme: &Theme) -> Option<AnyElement> {
        match &self.mode {
            Mode::Hints(h) => Some(self.labels(theme, h).into_any_element()),
            _ => None,
        }
    }

    /// The header's mode word (iter-864's terminal pill): PRFX, COPY, HINT or TERM.
    pub fn mode_word(&self) -> &'static str {
        match self.mode {
            Mode::Live => "TERM",
            Mode::Prefix(_) => "PRFX",
            Mode::Copy(_) => "COPY",
            Mode::Hints(_) => "HINT",
            Mode::Prompt(_) => "TERM",
        }
    }

    /// Copy mode's status for the header's capsule ("select  [0/3]"), or the `prefix :` command being typed; none otherwise.
    pub fn copy_status(&self) -> Option<String> {
        match &self.mode {
            Mode::Copy(c) => Some(c.status(&self.screen.term)),
            Mode::Prompt(text) => Some(format!(":{text}")),
            _ => None,
        }
    }

    /// iter-864's hint chips: the accent, 3 px past the label each side, a pixel in from its
    /// line, the typed letters kept dim; 12 px medium in the page's colour.
    fn labels(&self, theme: &Theme, h: &Hints) -> Div {
        let shown = h.items.iter().filter(|i| i.label.starts_with(&h.typed));
        let tags = shown.map(|i| {
            let x = sz::TERM_PAD_X + i.c0 as f32 * self.cell_w - sz::TERM_HINT_PAD;
            let y = sz::TERM_PAD_Y + i.row as f32 * sz::TERM_LINE + 1.0;
            let (done, rest) = i.label.split_at(h.typed.len());
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .h(px(sz::TERM_LINE - 2.0))
                .flex()
                .items_center()
                .px(px(sz::TERM_HINT_PAD))
                .rounded(px(sz::TERM_HINT_RADIUS()))
                .bg(theme.accent)
                .text_color(theme.bg)
                .font_family(MONO)
                .font_weight(FontWeight::MEDIUM)
                .text_size(px(sz::TERM_FONT))
                .child(
                    div()
                        .text_color(theme.bg.opacity(0.55))
                        .child(done.to_string()),
                )
                .child(rest.to_string())
        });
        div().absolute().inset_0().children(tags)
    }
}
