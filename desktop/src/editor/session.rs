//! One editor's nvim: started with the user's config (or `--clean` in tests), attached as a UI on the line grid with a grid per window (multigrid) in true colour with its command line, messages and menu left to us (no status line), its clipboard the desktop's, given the app's light or dark, and our shim (buffer list, a note's cursor line, `:ValerieRich`/`:ValerieRaw`); then the calls the view makes: open a file, resize, follow a note, paste, the mouse.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::Path;
use std::process::Command;

use futures::channel::mpsc::UnboundedReceiver;
use gpui::Hsla;
use rmpv::Value;

use super::rpc::{In, Nvim};
use crate::term::control::quote;
use crate::term::remote::line_over_ssh;

/// Tells the app about buffers (`valerie_bufs`), the split windows' places and buffers (`valerie_wins`), the cursor's line, column, the filetype, the mode and the visual selection's start (`valerie_line`), a yank's range (`valerie_yank`), the
/// rich/raw switch (`valerie_view`) and a written file (`valerie_wrote`), each as an `rpcnotify`
/// to every UI.
const SHIM: &str = r#"
local function bufs()
  local list = {}
  for _, b in ipairs(vim.api.nvim_list_bufs()) do
    if vim.bo[b].buflisted then
      list[#list + 1] = { b, vim.api.nvim_buf_get_name(b), vim.bo[b].modified }
    end
  end
  vim.rpcnotify(0, 'valerie_bufs', vim.api.nvim_get_current_buf(), list)
end
local g = vim.api.nvim_create_augroup('valerie', {})
vim.api.nvim_create_autocmd({ 'BufEnter', 'BufAdd', 'BufDelete', 'BufWritePost', 'BufModifiedSet' },
  { group = g, callback = function() vim.schedule(bufs) end })
local function wins()
  local list = {}
  for _, w in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    if vim.api.nvim_win_get_config(w).relative == '' then
      local p = vim.fn.win_screenpos(w)
      list[#list + 1] = { p[1] - 1, p[2] - 1, vim.api.nvim_win_get_buf(w) }
    end
  end
  vim.rpcnotify(0, 'valerie_wins', list)
end
vim.api.nvim_create_autocmd({ 'BufWinEnter', 'WinEnter', 'WinClosed', 'WinResized', 'VimResized', 'TabEnter' },
  { group = g, callback = function() vim.schedule(wins) end })
vim.api.nvim_create_autocmd('BufWritePost', { group = g, callback = function(a)
  vim.rpcnotify(0, 'valerie_wrote', vim.api.nvim_buf_get_name(a.buf))
end })
vim.api.nvim_create_autocmd('TextYankPost', { group = g, callback = function(a)
  local e = vim.v.event
  if e.operator ~= 'y' or vim.fn.reg_executing() ~= '' then return end
  local from, to = vim.api.nvim_buf_get_mark(a.buf, '['), vim.api.nvim_buf_get_mark(a.buf, ']')
  vim.rpcnotify(0, 'valerie_yank', from[1], from[2], to[1], math.min(to[2], 1e6), e.regtype == 'V')
end })
vim.api.nvim_create_autocmd({ 'CursorMoved', 'CursorMovedI', 'BufEnter', 'FileType', 'ModeChanged' }, { group = g, callback = function()
  -- a float's buffer (a plugin's menu, the autocommand window) is never the file shown
  if vim.api.nvim_win_get_config(0).relative ~= '' then return end
  vim.rpcnotify(0, 'valerie_line', vim.fn.line('.'), vim.fn.line('$'), vim.fn.col('.'),
    vim.fn.virtcol('.'), vim.bo.filetype, vim.fn.mode(), vim.fn.line('v'), vim.fn.col('v'))
end })
for _, v in ipairs({ 'Rich', 'Raw' }) do
  vim.api.nvim_create_user_command('Valerie' .. v, function()
    vim.b.valerie_raw = v == 'Raw'
    valerie_conceal(vim.api.nvim_get_current_win())
    vim.rpcnotify(0, 'valerie_view', v:lower())
  end, {})
end
-- window separators in the app's line colour, kept across colour schemes
local sep = vim.api.nvim_create_augroup('valerie_sep', {})
function _G.valerie_separator(fg)
  local set = function() vim.api.nvim_set_hl(0, 'WinSeparator', { fg = fg }) end
  set()
  vim.api.nvim_clear_autocmds({ group = sep })
  vim.api.nvim_create_autocmd('ColorScheme', { group = sep, callback = set })
end
bufs()
"#;

/// Opens a file, once nvim has started: before that nothing would tell the buffer's filetype, and
/// its own first file would take the window back.
const OPEN: &str = r#"
local path, line = ...
local function open()
  vim.cmd.edit(vim.fn.fnameescape(path))
  if line then
    pcall(vim.api.nvim_win_set_cursor, 0, { line, 0 })
    vim.cmd('normal! zz')
  end
end
if vim.v.vim_did_enter == 1 then return open() end
vim.api.nvim_create_autocmd('VimEnter', { once = true, callback = function() vim.schedule(open) end })
"#;

/// `nvim --embed ARGS` in `cwd`: here, or on `host` through its shared ssh connection (the
/// RPC rides ssh's stdio; a missing folder there leaves nvim in the home folder).
fn command(host: Option<&str>, cwd: &Path, args: &[&OsStr]) -> Command {
    let Some(host) = host else {
        let mut cmd = Command::new("nvim");
        cmd.arg("--embed").args(args).current_dir(cwd);
        return cmd;
    };
    let mut words = vec!["nvim".to_string(), "--embed".into()];
    words.extend(args.iter().map(|a| a.to_string_lossy().into_owned()));
    let words: Vec<String> = words.iter().map(|w| quote(w)).collect();
    let line = format!(
        "cd {} 2>/dev/null; exec {}",
        quote(&cwd.to_string_lossy()),
        words.join(" ")
    );
    line_over_ssh(host, &line)
}

/// nvim's arguments for `files` with `cmds` run once they are open (`-c`).
pub fn launch_args<S: AsRef<OsStr>>(files: &[S], cmds: &[String]) -> Vec<OsString> {
    let mut args = Vec::new();
    for c in cmds {
        args.extend([OsString::from("-c"), c.into()]);
    }
    args.push("--".into());
    args.extend(files.iter().map(|f| f.as_ref().to_owned()));
    args
}

pub struct Session {
    pub nvim: Nvim,
    size: (u16, u16),
}

impl Session {
    /// Starts nvim in `cwd` on `launch` (`launch_args`) at `cols` x `rows` cells, on `host` (over ssh, with that
    /// machine's config) when given. `clean` skips the user's config. The files go on the
    /// command line, so a config that restores the last session when started without one
    /// leaves it alone.
    pub fn start(
        host: Option<&str>,
        cwd: &Path,
        launch: &[OsString],
        size: (u16, u16),
        dark: bool,
        clean: bool,
    ) -> io::Result<(Session, UnboundedReceiver<In>)> {
        let clean_args: &[&OsStr] = if clean {
            &[OsStr::new("--clean"), OsStr::new("-n")]
        } else {
            &[]
        };
        let launch: Vec<&OsStr> = launch.iter().map(OsString::as_os_str).collect();
        let args = [clean_args, &launch].concat();
        let mut cmd = command(host, cwd, &args);
        if clean {
            // a test's nvim keeps its state (swap files, shada, undo) in the test's folder
            for (var, dir) in [("STATE", "state"), ("DATA", "data"), ("CACHE", "cache")] {
                cmd.env(format!("XDG_{var}_HOME"), cwd.join(".nvim").join(dir));
            }
        }
        let (nvim, rx) = Nvim::run(cmd)?;
        let opts = Value::Map(
            [
                ("rgb", true),
                ("ext_linegrid", true),
                ("ext_multigrid", true),
                ("ext_cmdline", true),
                ("ext_messages", true),
                ("ext_popupmenu", true),
            ]
            .into_iter()
            .map(|(k, v)| (k.into(), v.into()))
            .collect(),
        );
        nvim.call("nvim_ui_attach", vec![size.0.into(), size.1.into(), opts]);
        nvim.lua(SHIM, vec![]);
        nvim.lua(include_str!("window.lua"), vec![]);
        nvim.lua(include_str!("autoreload.lua"), vec![]);
        nvim.lua(include_str!("asks.lua"), vec![]);
        nvim.lua(include_str!("leader.lua"), vec![]);
        nvim.lua(include_str!("ai.lua"), vec![]);
        nvim.lua(include_str!("pick.lua"), vec![]);
        nvim.lua(include_str!("decor.lua"), vec![]);
        nvim.lua(include_str!("cmp.lua"), vec![]);
        nvim.lua(include_str!("paste.lua"), vec![]);
        nvim.lua(super::clip::PROVIDER, vec![]);
        let session = Session { nvim, size };
        session.background(dark);
        Ok((session, rx))
    }

    /// The app's light or dark, as nvim's `'background'` (the colour scheme follows it).
    pub fn background(&self, dark: bool) {
        let bg = if dark { "dark" } else { "light" };
        self.nvim.lua("vim.o.background = ...", vec![bg.into()]);
    }

    /// Window separators (`WinSeparator`) in `line`, the app's rule colour.
    pub fn separator(&self, line: Hsla) {
        let c = line.to_rgb();
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let fg = format!("#{:02x}{:02x}{:02x}", byte(c.r), byte(c.g), byte(c.b));
        self.nvim.lua("valerie_separator(...)", vec![fg.into()]);
    }

    /// Opens `path` in the current window (`:edit`), as a buffer of its own; the cursor on `line`
    /// (1-based), centred, when given.
    pub fn open(&self, path: &Path, line: Option<u32>) {
        let path = path.to_string_lossy().into_owned();
        let line = line.map_or(Value::Nil, |l| i64::from(l).into());
        self.nvim.lua(OPEN, vec![path.into(), line]);
    }

    /// Fits nvim's screen to the column; nothing is sent when the size is the same.
    pub fn resize(&mut self, size: (u16, u16)) {
        if size != self.size {
            self.size = size;
            let args = vec![size.0.into(), size.1.into()];
            self.nvim.call("nvim_ui_try_resize", args);
        }
    }

    /// Follows a buffer's lines: its whole text now, then every change.
    pub fn attach(&self, buf: i64) {
        let args = vec![buf.into(), true.into(), Value::Map(vec![])];
        self.nvim.call("nvim_buf_attach", args);
    }

    /// Pastes text as one undoable change, as if typed in the current mode.
    pub fn paste(&self, text: &str) {
        let args = vec![text.into(), true.into(), (-1).into()];
        self.nvim.call("nvim_paste", args);
    }

    /// A mouse button or the wheel at a cell: `("left", "press")`, `("wheel", "down")`.
    pub fn mouse(&self, button: &str, action: &str, mods: &str, cell: (usize, usize)) {
        let (row, col) = (cell.0 as u64, cell.1 as u64);
        let args = vec![
            button.into(),
            action.into(),
            mods.into(),
            0.into(),
            row.into(),
            col.into(),
        ];
        self.nvim.call("nvim_input_mouse", args);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(cmd: &Command) -> Vec<String> {
        cmd.get_args().map(|a| a.to_string_lossy().into()).collect()
    }

    #[test]
    fn here_nvim_runs_in_the_folder_there_over_ssh() {
        let file = [OsStr::new("--"), OsStr::new("/w/a b.rs")];
        let local = command(None, Path::new("/w"), &file);
        assert_eq!(local.get_program(), "nvim");
        assert_eq!(args(&local), ["--embed", "--", "/w/a b.rs"]);
        assert_eq!(local.get_current_dir(), Some(Path::new("/w")));
        let remote = command(Some("hub1"), Path::new("/w"), &file);
        assert_eq!(remote.get_program(), "ssh");
        let line = "cd '/w' 2>/dev/null; exec 'nvim' '--embed' '--' '/w/a b.rs'";
        assert_eq!(
            args(&remote)[args(&remote).len() - 3..],
            ["hub1", "--", line]
        );
        assert_eq!(remote.get_current_dir(), None);
    }
}
