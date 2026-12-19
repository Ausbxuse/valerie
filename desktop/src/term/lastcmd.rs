//! Alt-y / Alt-Shift-y (iter-864's lastcmd): the pane's last command and what it printed, found on the screen as iter-864 did without the shell's command log: the cursor's prompt line starts the same way as the nearest line above it, which holds the command; the lines between are its output.

use super::bell::Emu;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;
use gpui::Context;

use super::modes::SendLast;
use super::view::TermView;

/// Lines looked back for the previous prompt (iter-864's `LOOK_BACK`).
const LOOK_BACK: usize = 400;

/// The last command and its output, from the rows up to the cursor's (`cursor` its index).
pub fn guess(rows: &[String], cursor: usize) -> Option<(String, String)> {
    let cur = rows.get(cursor)?.trim_end();
    let prefix = prompt_prefix(cur)?;
    let at = (0..cursor).rev().find(|&i| rows[i].starts_with(prefix))?;
    let cmd = rows[at][prefix.len()..].trim().to_string();
    if cmd.is_empty() {
        return None;
    }
    Some((cmd, tidy(&rows[at + 1..cursor])))
}

/// The prompt's fixed part: up to the first prompt character (`❯ $ % # > » ➜`) and the space
/// after it.
fn prompt_prefix(line: &str) -> Option<&str> {
    let marks = ['❯', '$', '%', '#', '>', '»', '➜'];
    let (i, c) = line.char_indices().find(|(_, c)| marks.contains(c))?;
    let mut end = i + c.len_utf8();
    if line[end..].starts_with(' ') {
        end += 1;
    }
    Some(&line[..end])
}

/// The rows without the blank ones before and after.
fn tidy(rows: &[String]) -> String {
    let rows: Vec<&str> = rows.iter().map(|r| r.trim_end()).collect();
    let end = rows
        .iter()
        .rposition(|r| !r.is_empty())
        .map_or(0, |i| i + 1);
    let start = rows[..end]
        .iter()
        .position(|r| !r.is_empty())
        .unwrap_or(end);
    rows[start..end].join("\n")
}

/// The scrollback and screen up to the cursor, wrapped rows joined (as `capture-pane -J`),
/// and the cursor's row among them.
fn rows_to_cursor(term: &Emu) -> (Vec<String>, usize) {
    let g = term.grid();
    let cursor = g.cursor.point.line.0;
    let top = -(g.history_size().min(LOOK_BACK) as i32);
    let mut rows = vec![String::new()];
    for line in top..=cursor {
        let row = &g[Line(line)];
        let last = rows.last_mut().expect("one row");
        last.extend((0..g.columns()).map(|c| row[Column(c)].c));
        let wraps = row[Column(g.columns() - 1)].flags.contains(Flags::WRAPLINE);
        if !wraps && line < cursor {
            *last = last.trim_end().to_string();
            rows.push(String::new());
        }
    }
    let n = rows.len() - 1;
    (rows, n)
}

impl TermView {
    /// The last command and output to the window's agent, or a note that none was found.
    pub(super) fn send_last(&mut self, cx: &mut Context<Self>) {
        let (rows, cursor) = rows_to_cursor(&self.screen.term);
        match guess(&rows, cursor) {
            Some((cmd, output)) => cx.emit(SendLast { cmd, output }),
            None => {
                let note = "no last command: none found above the prompt";
                self.pointer.copied.say(note.into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(r: &[&str]) -> Vec<String> {
        r.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn finds_the_previous_prompt() {
        let table = [
            (
                &[
                    "❯ ls",
                    "a b",
                    "❯ cargo test",
                    "running 1",
                    "FAILED",
                    "",
                    "❯ ",
                ][..],
                Some(("cargo test", "running 1\nFAILED")),
            ),
            (
                &["~/src $ echo hi", "hi", "~/src $ "],
                Some(("echo hi", "hi")),
            ),
            (&["~/src $ true", "~/src $ "], Some(("true", ""))),
            (&["❯ ", "❯ "], None),
            (&["plain text", "no prompt"], None),
        ];
        for (r, want) in table {
            let r = rows(r);
            let got = guess(&r, r.len() - 1);
            let want = want.map(|(c, o)| (c.to_string(), o.to_string()));
            assert_eq!(got, want, "{r:?}");
        }
    }
}
