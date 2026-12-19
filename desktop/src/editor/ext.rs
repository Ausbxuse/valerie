//! nvim's externalised chrome as state (no gpui): the command line (`ext_cmdline`), the last message (`ext_messages`) and the completion menu (`ext_popupmenu`), which nvim then stops drawing into the grid.

use rmpv::Value;

/// The command line being typed (`:`, `/`, `?`, an `input()` prompt); the innermost level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cmdline {
    pub firstc: String,
    pub prompt: String,
    pub text: String,
    /// The caret, a byte offset into `text`.
    pub pos: usize,
    pub level: u64,
}

/// A message nvim showed (`msg_show`): its kind (`emsg`, `echo`, …) and its text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub kind: String,
    pub text: String,
    /// The command line it answers (`:pwd`), for a typed command's output.
    pub command: Option<String>,
}

impl Message {
    /// Errors draw in red, warnings in yellow.
    pub fn is_error(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "emsg" | "echoerr" | "lua_error" | "rpc_error" | "shell_err"
        )
    }

    pub fn is_warning(&self) -> bool {
        self.kind == "wmsg"
    }

    /// How long it stays (iter-864's linger): errors longest.
    pub fn linger(&self) -> std::time::Duration {
        let secs = if self.is_error() {
            6
        } else if self.is_warning() {
            5
        } else {
            4
        };
        std::time::Duration::from_secs(secs)
    }

    /// Shown in the header: anything but a typed command's output of several lines.
    pub fn in_header(&self) -> bool {
        self.command.is_none() || !self.text.trim_end_matches('\n').contains('\n')
    }

    /// The first line with words, and how many more there are.
    pub fn first(&self) -> (&str, usize) {
        let mut lines = self.text.lines().filter(|l| !l.trim().is_empty());
        (lines.next().unwrap_or_default().trim(), lines.count())
    }
}

/// The completion menu: its words, the selected one, and where it hangs from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Menu {
    /// (word, kind, menu) of each item.
    pub items: Vec<(String, String, String)>,
    pub selected: Option<usize>,
    /// The anchor cell (row, column); on the command line (`grid` -1) the column is the text's.
    pub at: (usize, usize),
    pub on_cmdline: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ext {
    pub cmdline: Option<Cmdline>,
    pub message: Option<Message>,
    pub menu: Option<Menu>,
    /// blink.cmp's menu, docs and signature help (cmp.lua; the user's completion plugin).
    pub cmp: super::cmp::Cmp,
    /// nvim's showmode and showcmd words (`recording @q`, `2d`).
    pub showmode: String,
    pub showcmd: String,
    /// The last command line run.
    ran: String,
    /// Counts the messages shown, so a repeat of the same words is still a new one.
    pub seq: u64,
}

impl Ext {
    /// Applies one call of an ext event; false when `name` isn't one.
    pub fn event(&mut self, name: &str, a: &[Value]) -> bool {
        match name {
            "cmdline_show" => self.cmdline = Some(cmdline(a)),
            "cmdline_pos" => {
                if let Some(c) = &mut self.cmdline {
                    c.pos = n(a, 0) as usize;
                }
            }
            "cmdline_hide" => {
                let aborted = a.get(1).and_then(Value::as_bool).unwrap_or(false);
                if let Some(c) = self.cmdline.take().filter(|_| !aborted) {
                    self.ran = format!("{}{}", c.firstc, c.text);
                }
            }
            "msg_show" => {
                let kind = a.first().and_then(Value::as_str).unwrap_or_default();
                let text = styled(a.get(1));
                // `return_prompt` and empty echoes carry nothing to read
                if kind != "return_prompt" && !text.trim().is_empty() {
                    self.seq += 1;
                    let typed = s(a, 6) == "typed_cmd" && is_output(kind);
                    self.message = Some(Message {
                        kind: kind.into(),
                        text,
                        command: typed.then(|| self.ran.clone()),
                    });
                }
            }
            // one nvim said by itself stays in the header for its time
            "msg_clear" => self.message = self.message.take().filter(|m| m.command.is_none()),
            "msg_showmode" => self.showmode = styled(a.first()),
            "msg_showcmd" => self.showcmd = styled(a.first()),
            "popupmenu_show" => self.menu = Some(menu(a)),
            "popupmenu_select" => {
                if let Some(m) = &mut self.menu {
                    m.selected = usize::try_from(i(a, 0)).ok();
                }
            }
            "popupmenu_hide" => self.menu = None,
            "cmdline_special_char"
            | "cmdline_block_show"
            | "cmdline_block_append"
            | "cmdline_block_hide"
            | "msg_ruler"
            | "msg_history_show"
            | "msg_history_clear" => {}
            _ => return false,
        }
        true
    }

    /// The register a macro is being recorded into.
    pub fn recording(&self) -> Option<char> {
        let (_, reg) = self.showmode.split_once("recording @")?;
        reg.chars().next().filter(|c| !c.is_whitespace())
    }

    /// The keys typed of an unfinished command (`2d`), a space as `␣`.
    pub fn pending(&self) -> Option<String> {
        let keys = self.showcmd.replace("<20>", "␣").replace(' ', "␣");
        (!keys.is_empty() && self.cmdline.is_none()).then_some(keys)
    }
}

/// Whether a typed command's message is its output, not a routine note (`:w`'s "written").
fn is_output(kind: &str) -> bool {
    let routine = [
        "bufwrite",
        "search_count",
        "search_cmd",
        "undo",
        "wildlist",
        "completion",
        "confirm",
        "progress",
    ];
    !routine.contains(&kind)
}

impl Cmdline {
    /// What is typed before and after the caret.
    pub fn split(&self) -> (&str, &str) {
        let at = (0..=self.pos.min(self.text.len()))
            .rev()
            .find(|&i| self.text.is_char_boundary(i))
            .unwrap_or(0);
        self.text.split_at(at)
    }
}

fn n(a: &[Value], k: usize) -> u64 {
    a.get(k).and_then(Value::as_u64).unwrap_or(0)
}

fn i(a: &[Value], k: usize) -> i64 {
    a.get(k).and_then(Value::as_i64).unwrap_or(-1)
}

fn s(a: &[Value], k: usize) -> String {
    a.get(k).and_then(Value::as_str).unwrap_or_default().into()
}

/// `[[attr, text, hl_id], …]` as plain text.
fn styled(v: Option<&Value>) -> String {
    let chunks = v.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let text = |c: &Value| c.as_array()?.get(1)?.as_str().map(str::to_owned);
    chunks.iter().filter_map(text).collect()
}

/// `cmdline_show [content, pos, firstc, prompt, indent, level, …]`.
fn cmdline(a: &[Value]) -> Cmdline {
    Cmdline {
        text: styled(a.first()),
        pos: n(a, 1) as usize,
        firstc: s(a, 2),
        prompt: s(a, 3),
        level: n(a, 5),
    }
}

/// `popupmenu_show [items, selected, row, col, grid]`; items are `[word, kind, menu, info]`.
fn menu(a: &[Value]) -> Menu {
    let list = a.first().and_then(Value::as_array).map_or(&[][..], |v| v);
    let item = |v: &Value| {
        let f = v.as_array().map_or(&[][..], Vec::as_slice);
        (s(f, 0), s(f, 1), s(f, 2))
    };
    Menu {
        items: list.iter().map(item).collect(),
        selected: usize::try_from(i(a, 1)).ok(),
        at: (n(a, 2) as usize, n(a, 3) as usize),
        on_cmdline: i(a, 4) == -1,
    }
}

#[cfg(test)]
#[path = "ext_tests.rs"]
mod tests;
