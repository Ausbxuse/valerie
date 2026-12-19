-- blink.cmp's completion menu, documentation and signature help drawn natively by the app
-- (editor/cmp*.rs, iter-864's valerie_cmp.lua). blink still decides what shows, what is selected
-- and what is accepted; its float windows are opened hidden (no scrollbar floats) and their
-- content sent instead, only when it changes:
--   rpcnotify(0, 'valerie_cmp', {
--     menu = { items = {{label, kind, detail, deprecated, {matched byte idx…}}}, selected (1-based
--              or 0), cmdline, row, col (0-based screen cell of the keyword; on the command line its byte) },
--     docs = { lines = {…}, spans = {{line, s, e, fg, bold, italic}}, sep, code = {line…}, top },
--     sig  = the same as docs, plus row, col (the cursor's screen cell) })
-- An empty table: everything closed.
local api = vim.api
local M = {}
_G.valerie_cmp = M

local MAX_ITEMS, MAX_DOC_LINES = 200, 80

local hl_cache = {}
local function hl_attrs(name)
  local a = hl_cache[name]
  if a == nil then
    local ok, h = pcall(api.nvim_get_hl, 0, { name = name, link = false })
    a = ok and h or {}
    hl_cache[name] = a
  end
  return a
end

-- A blink float's buffer: its lines (fences dropped, code lines marked) and blink's highlights.
local function window_content(w, ns)
  if not w or not w:is_open() then
    return nil
  end
  local buf, win = w:get_buf(), w:get_win()
  local raw = api.nvim_buf_get_lines(buf, 0, MAX_DOC_LINES, false)
  local lines, map, code, fence = {}, {}, {}, false
  for i, l in ipairs(raw) do
    if l:match '^%s*```' then
      fence = not fence
    else
      lines[#lines + 1] = l
      map[i - 1] = #lines - 1
      if fence then
        code[#code + 1] = #lines - 1
      end
    end
  end
  local spans, sep = {}, -1
  for _, m in ipairs(api.nvim_buf_get_extmarks(buf, ns, 0, -1, { details = true })) do
    local row, col, d = m[2], m[3], m[4]
    if d.virt_text and d.virt_text[1] and d.virt_text[1][2] == 'BlinkCmpDocSeparator' then
      sep = map[row] or -1
    elseif d.hl_group and map[row] then
      local a = hl_attrs(type(d.hl_group) == 'table' and d.hl_group[1] or d.hl_group)
      local e = (d.end_row or row) == row and (d.end_col or col) or #(raw[row + 1] or '')
      if a.fg or a.bold or a.italic then
        spans[#spans + 1] = { map[row], col, e, a.fg or -1, a.bold == true, a.italic == true }
      end
    end
  end
  local top = 0
  if win and api.nvim_win_is_valid(win) then
    top = vim.fn.line('w0', win) - 1
    top = map[top] or top
  end
  return { lines = lines, spans = spans, sep = sep, code = code, top = top }
end

local function cursor_cell()
  local pos = vim.fn.screenpos(0, vim.fn.line '.', vim.fn.col '.')
  return math.max(pos.row - 1, 0), math.max(pos.col - 1, 0)
end

local function menu_state(cfg)
  local menu = package.loaded['blink.cmp.completion.windows.menu']
  if not (menu and menu.win:is_open() and menu.context and #menu.items > 0) then
    return nil
  end
  local ctx = menu.context
  local kinds = require('blink.cmp.types').CompletionItemKind
  local items, labels = {}, {}
  for i = 1, math.min(#menu.items, MAX_ITEMS) do
    local it = menu.items[i]
    local d = type(it.labelDetails) == 'table' and it.labelDetails or {}
    local label = tostring(it.label or ''):gsub('\n', '↲')
    labels[i] = label
    local desc = type(d.description) == 'string' and d.description or ''
    local det = type(d.detail) == 'string' and d.detail or ''
    local old = it.deprecated == true or (type(it.tags) == 'table' and vim.tbl_contains(it.tags, 1))
    items[i] = { label, it.kind_name or kinds[it.kind] or 'Text', desc ~= '' and desc or det, old, {} }
  end
  local ok, matched = pcall(function()
    local fuzzy = require 'blink.cmp.fuzzy'
    local range = cfg.completion.keyword.range
    return fuzzy.fuzzy_matched_indices(ctx.get_line(), ctx.get_cursor()[2], labels, range)
  end)
  for i = 1, #items do
    items[i][5] = ok and type(matched) == 'table' and matched[i] or {}
  end
  local out = { items = items, selected = menu.selected_item_idx or 0 }
  out.cmdline = api.nvim_get_mode().mode == 'c'
  local start = math.max((ctx.bounds and ctx.bounds.start_col or 1) - 1, 0)
  if out.cmdline then
    out.row, out.col = 0, start
  else
    local pos = vim.fn.screenpos(0, ctx.get_cursor()[1], start + 1)
    if pos.row == 0 then
      out.row, out.col = cursor_cell()
    else
      out.row, out.col = pos.row - 1, pos.col - 1
    end
  end
  return out
end

function M.state()
  local okc, cfg = pcall(require, 'blink.cmp.config')
  if not package.loaded['blink.cmp'] or not okc then
    return {}
  end
  local ns, st = cfg.appearance.highlight_ns, {}
  st.menu = menu_state(cfg)
  local docs = package.loaded['blink.cmp.completion.windows.documentation']
  if st.menu and docs then
    st.docs = window_content(docs.win, ns)
  end
  local sig = package.loaded['blink.cmp.signature.window']
  st.sig = sig and window_content(sig.win, ns)
  if st.sig then
    st.sig.row, st.sig.col = cursor_cell()
  end
  return st
end

local last, pending = {}, false
local function push()
  pending = false
  local ok, st = pcall(M.state)
  st = ok and st or {}
  if not vim.deep_equal(st, last) then
    last = st
    pcall(vim.rpcnotify, 0, 'valerie_cmp', st)
  end
end

function M.schedule()
  if not pending then
    pending = true
    vim.schedule(push)
  end
end

local function wrap(mod, name)
  local f = mod[name]
  if type(f) == 'function' then
    mod[name] = function(...)
      local r = { f(...) }
      M.schedule()
      return unpack(r)
    end
  end
end

-- blink's window class: opened hidden (the app draws the content), no scrollbar floats.
local hooked = false
local function hook()
  local ok, Win = pcall(require, 'blink.cmp.lib.window')
  if hooked or not package.loaded['blink.cmp'] or not ok or type(Win) ~= 'table' then
    return
  end
  hooked = true
  local open, close = Win.open, Win.close
  Win.open = function(self, ...)
    if self.scrollbar then
      pcall(function()
        self.scrollbar:update()
      end)
      self.scrollbar = nil
    end
    local r = open(self, ...)
    if self.id and api.nvim_win_is_valid(self.id) then
      pcall(api.nvim_win_set_config, self.id, { hide = true })
    end
    M.schedule()
    return r
  end
  Win.close = function(self, ...)
    local r = close(self, ...)
    M.schedule()
    return r
  end
  local mods = { 'blink.cmp.completion.windows.menu', 'blink.cmp.completion.windows.documentation',
    'blink.cmp.signature.window' }
  local fns = { 'open_with_items', 'set_selected_item_idx', 'update_position',
    'open_with_signature_help', 'scroll_up', 'scroll_down', 'show_item' }
  for _, name in ipairs(mods) do
    local okm, mod = pcall(require, name)
    for _, fn in ipairs(okm and type(mod) == 'table' and fns or {}) do
      wrap(mod, fn)
    end
  end
end

-- In the app, moving through the menu shows the item's docs instead of inserting it; no ghost
-- text; prose waits for 3 letters (this instance only: blink reads these at run time).
local PROSE = { markdown = true, text = true }
local function gui_selection()
  local okc, cfg = pcall(require, 'blink.cmp.config')
  if not okc or type(cfg) ~= 'table' or not cfg.completion or M.tuned then
    return
  end
  M.tuned = true
  local c = cfg.completion
  if c.list and c.list.selection then
    c.list.selection.auto_insert = false
  end
  if c.ghost_text then
    c.ghost_text.enabled = false
  end
  if c.documentation then
    c.documentation.auto_show, c.documentation.auto_show_delay_ms = true, 120
  end
  local s = cfg.sources
  local orig = s and s.min_keyword_length
  if s then
    s.min_keyword_length = function(ctx)
      local n = tonumber(type(orig) == 'function' and orig(ctx) or orig) or 0
      local ok, ft = pcall(function()
        return vim.bo[ctx and ctx.bufnr or 0].filetype
      end)
      return (ok and PROSE[ft]) and math.max(n, 3) or n
    end
  end
end

local group = api.nvim_create_augroup('valerie_cmp', { clear = true })
api.nvim_create_autocmd('ColorScheme', { group = group, callback = function() hl_cache = {} end })
api.nvim_create_autocmd({ 'InsertEnter', 'CmdlineEnter' }, {
  group = group,
  callback = function()
    hook()
    gui_selection()
    vim.schedule(function()
      hook()
      gui_selection()
    end)
  end,
})
api.nvim_create_autocmd({ 'InsertLeave', 'CmdlineLeave', 'ModeChanged', 'CursorMovedI',
  'TextChangedI', 'CmdlineChanged', 'WinScrolled', 'BufLeave' }, {
  group = group,
  callback = function()
    if next(last) ~= nil or package.loaded['blink.cmp'] then
      M.schedule()
    end
  end,
})
