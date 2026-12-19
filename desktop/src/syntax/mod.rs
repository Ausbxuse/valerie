//! Syntax colours for code in the app, as iter-864: a headless `nvim` with the user's config highlights a block (his FileType autocmds pick treesitter or `:syntax`, his colour scheme colours it; syntax.lua), once per block and theme; the answer is cached and the windows redrawn.
//!
//! API: `init(cx)` once; `card(lang, lines, theme, line)` a fenced block; `spans(lang, lines, dark)` while drawing (`None` until the answer is
//! back, the block drawn plain meanwhile); `line(text, spans)` one coloured line.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui::{
    AnyElement, App, HighlightStyle, IntoElement, ParentElement, SharedString, Styled, StyledText,
};
use rmpv::Value;

use crate::editor::rpc::{In, Nvim};

mod decode;

/// Highlight runs of one line (byte ranges).
pub type Spans = Vec<(Range<usize>, HighlightStyle)>;

/// A block's runs, line by line.
pub type Block = Arc<Vec<Spans>>;

/// How far a step row's command colours move toward the row's text colour (iter-864's
/// `CMD_DIM`, his "dimmed syntax highlight": the hue kept, the row stays quiet).
pub const QUIET: f32 = 0.5;

/// `spans` with each colour moved `k` toward `base` (mixed in RGB) and no bold: a step row's.
pub fn quieted(spans: &Spans, base: gpui::Hsla, k: f32) -> Spans {
    let toward = |c: gpui::Hsla| {
        let (a, b) = (c.to_rgb(), base.to_rgb());
        let m = |x: f32, y: f32| x + (y - x) * k;
        gpui::Hsla::from(gpui::Rgba {
            r: m(a.r, b.r),
            g: m(a.g, b.g),
            b: m(a.b, b.b),
            a: m(a.a, b.a),
        })
    };
    spans
        .iter()
        .map(|(r, s)| {
            let quiet = HighlightStyle {
                color: s.color.map(toward),
                font_weight: None,
                ..*s
            };
            (r.clone(), quiet)
        })
        .collect()
}

/// Bytes of a line sent to nvim (a minified line costs it per byte).
const MAX_LINE: usize = 1000;

const SHIM: &str = concat!(
    "_G.valerie_syntax = (function()\n",
    include_str!("syntax.lua"),
    "\nend)()"
);

const ASK: &str = "local key, name, lines, bg = ...
if vim.o.background ~= bg then vim.o.background = bg end
local ok, out = pcall(_G.valerie_syntax.highlight, name, lines)
vim.rpcnotify(0, 'valerie_syntax', key, ok and out or vim.empty_dict())";

#[derive(Default)]
struct State {
    nvim: Option<Nvim>,
    failed: bool,
    done: HashMap<u64, Block>,
    asked: HashMap<u64, Vec<String>>,
    wake: Option<UnboundedSender<()>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Redraws the windows whenever a block's colours come back.
pub fn init(cx: &mut App) {
    let (tx, mut rx) = unbounded();
    STATE.lock().unwrap().get_or_insert_default().wake = Some(tx);
    cx.spawn(async move |cx| {
        while rx.next().await.is_some() {
            cx.update(|cx| cx.refresh_windows());
        }
    })
    .detach();
}

/// The colours of `lines` as a fenced block in `lang`, if back; the first sight asks nvim.
pub fn spans<S: AsRef<str>>(lang: &str, lines: &[S], dark: bool) -> Option<Block> {
    file_spans(&lang_file(lang)?, lines, dark)
}

/// The colours of `lines` as (part of) the file `path` (its name picks the filetype).
pub fn file_spans<S: AsRef<str>>(path: &str, lines: &[S], dark: bool) -> Option<Block> {
    let name = path.rsplit('/').next().unwrap_or(path).to_owned();
    let lines: Vec<&str> = lines.iter().map(|l| cap(l.as_ref())).collect();
    let key = key_of(&(&name, &lines, dark));
    let mut guard = STATE.lock().ok()?;
    let st = guard.get_or_insert_default();
    if let Some(b) = st.done.get(&key) {
        return Some(b.clone());
    }
    if let Entry::Vacant(e) = st.asked.entry(key) {
        e.insert(lines.iter().map(|&l| l.to_owned()).collect());
        let nvim = nvim(st)?;
        let lines = Value::Array(lines.iter().map(|&l| l.into()).collect());
        let bg = if dark { "dark" } else { "light" };
        let args = vec![format!("{key:x}").into(), name.into(), lines, bg.into()];
        nvim.lua(ASK, args);
    }
    None
}

/// A fenced block in `lang`: a code card (prose_el) in nvim's colours for it, plain until they're back.
/// `line` draws line `i` (tabs as spaces) in its colours (the reply's selectable code line); the
/// lines pan sideways (block `id`) when wider than the card.
pub fn card(
    lang: &str,
    lines: &[String],
    (id, theme): (&str, &crate::theme::Theme),
    line: impl Fn(usize, &str, Option<&Spans>) -> AnyElement,
) -> gpui::Div {
    let shown: Vec<String> = lines.iter().map(|l| l.replace('\t', "    ")).collect();
    let hl = spans(lang, &shown, theme.dark);
    let row = |(i, l): (usize, &String)| {
        let el = line(i, l, hl.as_ref().and_then(|h| h.get(i)));
        gpui::div().whitespace_nowrap().child(el)
    };
    let card = crate::agents::prose_el::code_card::<&str>(&[], theme);
    let pad = crate::theme::size::CODE_PAD_X();
    // at its widest line's width (the scroller lays it out in a row), so it can overflow
    let rows = gpui::div()
        .flex_none()
        .min_w_full()
        // panned to its end, the widest line stops short of the copy button (iter-864 copyicon)
        .pr(gpui::px(
            crate::theme::size::cp(8.0) + crate::theme::size::CARD_BUTTON(),
        ))
        .flex()
        .flex_col()
        .children(shown.iter().enumerate().map(row));
    let lines = crate::agents::code_pan::pan(id, rows)
        .mx(gpui::px(-pad))
        .px(gpui::px(pad));
    card.child(lines)
}

/// One line of code in its colours (the card's text colour under them).
pub fn line(text: &str, spans: Option<&Spans>) -> AnyElement {
    let shown = if text.is_empty() { " " } else { text };
    let runs = spans
        .filter(|_| !text.is_empty())
        .cloned()
        .unwrap_or_default();
    StyledText::new(SharedString::from(shown.to_owned()))
        .with_highlights(runs)
        .into_any_element()
}

/// A fenced block's language as a file name nvim picks the filetype from.
pub fn lang_file(lang: &str) -> Option<String> {
    let ext = match lang.trim().to_ascii_lowercase().as_str() {
        "" | "text" | "txt" | "table" | "plain" | "console" | "output" => return None,
        "rust" | "rs" => "rs".to_owned(),
        "python" | "py" => "py".to_owned(),
        "bash" | "sh" | "shell" | "zsh" | "shellsession" => "sh".to_owned(),
        "javascript" | "js" => "js".to_owned(),
        "typescript" | "ts" => "ts".to_owned(),
        "yaml" | "yml" => "yaml".to_owned(),
        "markdown" | "md" => "md".to_owned(),
        "c++" | "cpp" => "cpp".to_owned(),
        other => other.to_owned(),
    };
    Some(format!("snippet.{ext}"))
}

fn cap(l: &str) -> &str {
    let mut end = l.len().min(MAX_LINE);
    while !l.is_char_boundary(end) {
        end -= 1;
    }
    &l[..end]
}

fn key_of(v: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// The highlighting nvim, started on first use (never again once it failed to start).
fn nvim(st: &mut State) -> Option<&Nvim> {
    if st.nvim.is_none() && !st.failed {
        let args = ["--headless", "-n", "-i", "NONE"].map(std::ffi::OsStr::new);
        match Nvim::spawn(&args, &std::env::temp_dir()) {
            Ok((nvim, rx)) => {
                nvim.lua(SHIM, vec![]);
                std::thread::spawn(move || listen(rx));
                st.nvim = Some(nvim);
            }
            Err(_) => st.failed = true,
        }
    }
    st.nvim.as_ref()
}

/// nvim's answers into the cache, each one waking the windows; an exit lets the next ask restart it.
fn listen(mut rx: futures::channel::mpsc::UnboundedReceiver<In>) {
    while let Some(msg) = futures::executor::block_on(rx.next()) {
        let mut guard = STATE.lock().unwrap();
        let st = guard.get_or_insert_default();
        match msg {
            In::Notify(m, args) if m == "valerie_syntax" => {
                let key = args.first().and_then(Value::as_str);
                let key = key.and_then(|k| u64::from_str_radix(k, 16).ok());
                let Some(lines) = key.and_then(|k| st.asked.get(&k)) else {
                    continue;
                };
                let block = decode::decode(args.get(1).unwrap_or(&Value::Nil), lines);
                st.done.insert(key.unwrap_or_default(), Arc::new(block));
                if let Some(w) = &st.wake {
                    let _ = w.unbounded_send(());
                }
            }
            In::Exited => {
                st.nvim = None;
                st.asked.clear();
                return;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests;
