//! The user's tmux prefix in the app's terminals, as iter-864 read it: the prefix key and the prefix table's `bind`/`unbind` lines from their tmux config (read, never sourced), each bound command turned into what the app does for it.

use std::path::PathBuf;
use std::sync::OnceLock;

use super::keymap::Prefix;
use crate::shell::keymap::Action;

/// The prefix when no config names one (the user's: home-manager's `shortcut = "f"`).
const DEFAULT_PREFIX: &str = "C-f";

/// What a key after the prefix does, bound in the config.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bound {
    Act(Prefix),
    /// A harmless tmux command run as it is (`set-option` and friends).
    Tmux(String),
}

/// The prefix and the config's own prefix-table lines, keys spelled as the keymap matches them
/// (`a`, `Y`, `enter`, `ctrl+p`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// The prefix as tmux names it (`C-f`), for `send-keys` when it goes through.
    pub tmux: String,
    /// The prefix as the keymap spells it (`ctrl+f`).
    pub key: String,
    /// The keys panel's title for the prefix's keys: "After the prefix, Ctrl-f".
    pub title: String,
    /// (key, what it does, the bound command); the app's own meaning wins only where the
    /// config binds nothing it can do.
    pub binds: Vec<(String, Bound, String)>,
    /// Keys the config unbinds (or binds to something nothing here does).
    pub unbound: Vec<String>,
}

/// The config read once, on first use.
pub fn config() -> &'static Config {
    static CONFIG: OnceLock<Config> = OnceLock::new();
    CONFIG.get_or_init(|| {
        let text = config_path().and_then(|p| std::fs::read_to_string(p).ok());
        Config::parse(text.as_deref().unwrap_or(""))
    })
}

/// The user's tmux config: `$XDG_CONFIG_HOME/tmux/tmux.conf`, `~/.config/tmux/tmux.conf`
/// (where home-manager writes it), `~/.tmux.conf`.
pub fn config_path() -> Option<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let mut c = Vec::new();
    c.extend(env("XDG_CONFIG_HOME").map(|x| x.join("tmux/tmux.conf")));
    if let Some(h) = env("HOME") {
        c.push(h.join(".config/tmux/tmux.conf"));
        c.push(h.join(".tmux.conf"));
    }
    c.into_iter().find(|p| p.is_file())
}

impl Config {
    /// The config's prefix and prefix-table lines (later lines win, as tmux reads them).
    pub fn parse(text: &str) -> Config {
        let mut c = Config::default();
        let mut prefix = DEFAULT_PREFIX.to_string();
        for line in logical_lines(text) {
            let words = split_words(&line);
            match words.first().map(String::as_str) {
                Some("set" | "set-option") => {
                    let mut it = words[1..].iter().filter(|w| !w.starts_with('-'));
                    if it.next().map(String::as_str) == Some("prefix") {
                        prefix = it.next().cloned().unwrap_or(prefix);
                    }
                }
                Some("bind" | "bind-key") => c.bind(&words[1..]),
                Some("unbind" | "unbind-key") => c.unbind(&words[1..]),
                _ => {}
            }
        }
        c.key = spell(&prefix);
        c.title = format!("After the prefix, {}", crate::keys::local::cap(&c.key));
        c.tmux = prefix;
        c
    }

    /// What `key` (spelled) does after the prefix, by the config: `None` when it says nothing,
    /// `Some(None)` when it unbound the key.
    pub fn lookup(&self, key: &str) -> Option<Option<&Bound>> {
        if let Some((_, b, _)) = self.binds.iter().find(|(k, ..)| k == key) {
            return Some(Some(b));
        }
        self.unbound.iter().any(|k| k == key).then_some(None)
    }

    fn forget(&mut self, key: &str) {
        self.binds.retain(|(k, ..)| k != key);
        self.unbound.retain(|k| k != key);
    }

    fn bind(&mut self, args: &[String]) {
        let Some((key, cmd)) = prefix_table(args) else {
            return;
        };
        let key = spell(&key);
        self.forget(&key);
        match translate(&cmd) {
            Some(b) => self.binds.push((key, b, cmd.join(" "))),
            None => self.unbound.push(key),
        }
    }

    fn unbind(&mut self, args: &[String]) {
        if let Some(key) = prefix_key(args) {
            let key = spell(&key);
            self.forget(&key);
            self.unbound.push(key);
        }
    }
}

/// A `bind`'s key and command when it is in the prefix table.
fn prefix_table(args: &[String]) -> Option<(String, Vec<String>)> {
    let (mut table, mut i) = ("prefix", 0);
    while let Some(a) = args.get(i).map(String::as_str) {
        match a {
            "-T" => {
                table = args.get(i + 1).map_or("", String::as_str);
                i += 1;
            }
            "-N" => i += 1,
            "-n" => table = "root",
            _ if a.len() > 1 && a.starts_with('-') => {}
            _ => break,
        }
        i += 1;
    }
    let key = args.get(i).filter(|_| table == "prefix")?;
    let cmd = args[i + 1..].to_vec();
    (!cmd.is_empty()).then(|| (key.clone(), cmd))
}

/// An `unbind`'s key when it is in the prefix table.
fn prefix_key(args: &[String]) -> Option<String> {
    let (mut table, mut i) = ("prefix", 0);
    while let Some(a) = args.get(i).map(String::as_str) {
        match a {
            "-T" => {
                table = args.get(i + 1).map_or("", String::as_str);
                i += 1;
            }
            "-n" => table = "root",
            "-a" => return None,
            _ if a.len() > 1 && a.starts_with('-') => {}
            _ => return (table == "prefix").then(|| a.to_string()),
        }
        i += 1;
    }
    None
}

/// A bound command as what the app does for it (iter-864's `translate`); `None`: nothing here
/// does it (tmux's own UIs need a client to draw on, the user's scripts drive their own server).
pub fn translate(words: &[String]) -> Option<Bound> {
    use Action as A;
    let text = words.join(" ");
    let has = |flag: char| {
        words[1..]
            .iter()
            .any(|w| w.starts_with('-') && w.contains(flag))
    };
    let act = |p: Prefix| Some(Bound::Act(p));
    let win = |a: A| act(Prefix::Window(a));
    match words.first()?.as_str() {
        "send-prefix" => act(Prefix::PassThrough),
        "new-window" | "neww" | "split-window" | "splitw" => win(A::NewTerminal),
        "copy-mode" => act(Prefix::Copy),
        "resize-pane" | "resizep" if has('Z') => win(A::Maximise),
        "kill-pane" | "killp" => win(A::Close),
        "confirm-before" | "confirm" if text.ends_with("kill-pane") => win(A::Close),
        "last-pane" | "lastp" => win(A::FocusPrevious),
        "last-window" | "last" => win(A::DeskBefore),
        "select-pane" | "selectp" if has('L') => win(A::FocusLeft),
        "select-pane" | "selectp" if has('R') => win(A::FocusRight),
        "swap-pane" | "swapp" if has('U') => win(A::MoveLeft),
        "swap-pane" | "swapp" if has('D') => win(A::MoveRight),
        "command-prompt" if words.len() == 1 => act(Prefix::Prompt),
        "command-prompt" if text.contains("rename-window") => win(A::RenameWindow),
        "command-prompt" | "find-window" if text.contains("find-window") => act(Prefix::Hints),
        "list-keys" | "lsk" => win(A::KeysHelp),
        "set" | "set-option" | "setw" | "set-window-option" => Some(Bound::Tmux(text)),
        "run-shell" | "run" => script(&text),
        _ => None,
    }
}

/// The user's tmux scripts, by their meaning here.
fn script(text: &str) -> Option<Bound> {
    let p = if text.contains("pane-manager.sh close") || text.contains("stack_close.sh") {
        Prefix::Window(Action::Close)
    } else if text.contains("workbench.sh new") {
        Prefix::Window(Action::NewDesk)
    } else if text.contains("pane-manager.sh terminal") {
        Prefix::Window(Action::NewTerminal)
    } else if text.contains("last-command.sh copy") || text.contains("last-command.sh paste") {
        Prefix::SendLast
    } else {
        return None;
    };
    Some(Bound::Act(p))
}

/// A tmux key name as the keymap spells it: `C-f` → `ctrl+f`, `M-Enter` → `alt+enter`,
/// `Space` → `space`, `Y` → `Y`.
pub fn spell(tmux: &str) -> String {
    let mut rest = tmux;
    let mut out = String::new();
    while rest.len() > 2 && rest.as_bytes()[1] == b'-' {
        match &rest[..2] {
            "C-" => out.push_str("ctrl+"),
            "M-" => out.push_str("alt+"),
            "S-" => out.push_str("shift+"),
            _ => break,
        }
        rest = &rest[2..];
    }
    let named = [
        "Enter", "Space", "Escape", "Tab", "Up", "Down", "Left", "Right",
    ];
    let base = match rest {
        "PPage" => "pageup".to_string(),
        "NPage" => "pagedown".to_string(),
        "BSpace" => "backspace".to_string(),
        r if named.contains(&r) => r.to_ascii_lowercase(),
        r => r.to_string(),
    };
    out + &base
}

/// Lines with `\`-newline continuations joined and comments gone.
pub fn logical_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for raw in text.lines() {
        let line = raw.trim_end();
        if let Some(head) = line.strip_suffix('\\') {
            cur.push_str(head);
            cur.push(' ');
            continue;
        }
        cur.push_str(line);
        let l = std::mem::take(&mut cur).trim().to_string();
        if !l.is_empty() && !l.starts_with('#') {
            out.push(l);
        }
    }
    out
}

/// A config line's words, tmux's quoting undone (`'…'`, `"…"`, `\;`, `{ … }` as one word).
pub fn split_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let (mut quote, mut braces, mut any) = (None, 0, false);
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') if braces == 0 => (quote, any) = (Some(c), true),
            (None, '\\') => cur.extend(chars.next()),
            (None, '{') => (braces, any) = (braces + 1, true),
            (None, '}') if braces > 0 => braces -= 1,
            (None, '#') if braces == 0 && cur.is_empty() && !any => break,
            (None, c) if c.is_whitespace() && braces == 0 => {
                if any || !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            (None, c) => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any || !cur.is_empty() {
        words.push(cur);
    }
    words
}

#[cfg(test)]
#[path = "prefix_tests.rs"]
mod tests;
