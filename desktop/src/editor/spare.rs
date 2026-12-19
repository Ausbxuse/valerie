//! One nvim kept ahead (iter-864 kept its nvim running): started with the user's config when the keys have rested, idle until the next file opened on this machine takes it, so a file is drawn without waiting for the config to load.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::time::Duration;

use futures::channel::mpsc::UnboundedReceiver;
use gpui::{App, Context, Task};
use rmpv::Value;

use super::life::read;
use super::rpc::In;
use super::session::{Session, launch_args};
use super::view::EditorView;
use crate::shim::setup::state_dir;

/// How long the keys rest before it is started.
const REST: Duration = Duration::from_secs(2);

type Spare = (Session, UnboundedReceiver<In>);

thread_local! {
    static SPARE: RefCell<Option<Spare>> = const { RefCell::new(None) };
    static WAIT: RefCell<Option<Task<()>>> = const { RefCell::new(None) };
    static DARK: Cell<bool> = const { Cell::new(true) };
}

/// The files become its arguments as if it was started on them; the name it was started with
/// (an argument, or a config that restores sessions would open the last one) goes.
const TAKE: &str = r#"
local files, line, cwd = ...
local blank = vim.api.nvim_get_current_buf()
pcall(vim.api.nvim_set_current_dir, cwd)
local ok, err = pcall(vim.cmd.args, { args = vim.tbl_map(vim.fn.fnameescape, files), magic = { file = false } })
if not ok then vim.notify(err, vim.log.levels.ERROR) end
if vim.api.nvim_get_current_buf() ~= blank then
  pcall(vim.api.nvim_buf_delete, blank, { force = true })
end
if line then
  pcall(vim.api.nvim_win_set_cursor, 0, { line, 0 })
  vim.cmd('normal! zz')
end
"#;

/// While it waits: the highlighting of the kinds of file opened lately (nvim compiles each
/// kind's once, 90 ms for Python), a piece at a time, until it is taken.
const WARM: &str = r#"
local blank = vim.api.nvim_get_current_buf()
local function warm()
  local seen, todo = {}, {}
  for _, file in ipairs(vim.list_slice(vim.v.oldfiles, 1, 40)) do
    local kind = vim.filetype.match({ filename = file })
    local lang = kind and vim.treesitter.language.get_lang(kind)
    if lang and not seen[lang] then
      seen[lang] = true
      for _, part in ipairs({ 'highlights', 'injections', 'folds' }) do todo[#todo + 1] = { lang, part } end
    end
  end
  local function step()
    local next = table.remove(todo, 1)
    if not next or not vim.api.nvim_buf_is_valid(blank) then return end
    pcall(vim.treesitter.query.get, next[1], next[2])
    vim.defer_fn(step, 1)
  end
  step()
end
-- once the config and what it loads late are there
local function later() vim.defer_fn(warm, 500) end
if vim.v.vim_did_enter == 1 then return later() end
vim.api.nvim_create_autocmd('VimEnter', { once = true, callback = later })
"#;

/// A key was pressed, or the app started: without a spare, one starts once the keys rest.
pub fn rest(cx: &App) {
    if SPARE.with_borrow(Option::is_some) {
        return;
    }
    let wait = cx.spawn(async move |cx| {
        cx.background_executor().timer(REST).await;
        start();
    });
    WAIT.set(Some(wait));
}

fn start() {
    let name = state_dir().join("spare").to_string_lossy().into_owned();
    let launch = launch_args(&[name], &[]);
    let home = std::env::var("HOME").unwrap_or_else(|_| "/".into());
    let home = Path::new(&home);
    if let Ok(spare) = Session::start(None, home, &launch, (80, 24), DARK.get(), false) {
        spare.0.nvim.lua(WARM, Vec::new());
        SPARE.set(Some(spare));
    }
}

impl EditorView {
    /// The spare nvim on `files`, the first at `line`; false when there is none to take.
    pub(super) fn take_spare(
        &mut self,
        files: &[String],
        line: Option<u32>,
        cx: &mut Context<Self>,
    ) -> bool {
        DARK.set(self.look.0);
        let spare = SPARE.take();
        rest(cx);
        let Some((session, mut rx)) = spare else {
            return false;
        };
        // what it drew while it waited; what it said then was about no file of this column's
        while let Ok(msg) = rx.try_recv() {
            match msg {
                In::Notify(method, args) if method == "redraw" => _ = self.screen.apply(&args),
                In::Exited => return false,
                _ => {}
            }
        }
        session.background(self.look.0);
        session.separator(self.look.1);
        let line = line.map_or(Value::Nil, |l| i64::from(l).into());
        let files = files.iter().map(|f| f.as_str().into()).collect();
        let cwd = self.cwd.to_string_lossy().into_owned();
        session
            .nvim
            .lua(TAKE, vec![Value::Array(files), line, cwd.into()]);
        self.session = Some(session);
        self._reader = read(rx, cx);
        true
    }
}
