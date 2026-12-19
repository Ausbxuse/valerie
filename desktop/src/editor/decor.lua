-- The code view's gutter, git bars, indent guides and breadcrumbs are drawn by the app
-- (editor/decor*.rs, iter-864's zed-editor). In a native window (a code buffer alone in its
-- tabpage) this switches nvim's own number, sign, fold and cursorline columns off (the user's
-- values kept in w:valerie_wo and put back when the window stops being native, e.g. a split)
-- and sends what the app needs:
--   rpcnotify(0, 'valerie_editor', { native, win, sw, leftcol, hunks = {{start, count, kind}},
--     diags = {{lnum, col, end_lnum, end_col, severity, message, source, code}},
--     folds = {{first, last}}, crumbs = {{keyword, name}}, colors = {kw, fn, ty} })
-- Lines 1-based, columns 0-based bytes; coalesced after the events that change any of it.
local api = vim.api
local group = api.nvim_create_augroup('valerie_editor', { clear = true })

local prose = {
  markdown = true, text = true, gitcommit = true, help = true, rst = true, tex = true,
  plaintex = true, mail = true, org = true, norg = true, asciidoc = true, typst = true, [''] = true,
}

local function is_code(buf)
  local ft = vim.bo[buf].filetype
  return vim.bo[buf].buftype == '' and not prose[ft] and not ft:match '^markdown%.'
end

local function normal_wins(tab)
  local out = {}
  for _, w in ipairs(api.nvim_tabpage_list_wins(tab)) do
    if api.nvim_win_get_config(w).relative == '' then
      out[#out + 1] = w
    end
  end
  return out
end

local function is_native(win)
  if not api.nvim_win_is_valid(win) or api.nvim_win_get_config(win).relative ~= '' then
    return false
  end
  return #normal_wins(api.nvim_win_get_tabpage(win)) == 1 and is_code(api.nvim_win_get_buf(win))
end

local OFF = { number = false, relativenumber = false, signcolumn = 'no', foldcolumn = '0',
  statuscolumn = '', cursorline = false }

local function apply(win)
  local wo = vim.wo[win]
  if is_native(win) then
    if not vim.w[win].valerie_wo then
      local saved = {}
      for k in pairs(OFF) do
        saved[k] = wo[k]
      end
      vim.w[win].valerie_wo = saved
    end
    for k, v in pairs(OFF) do
      if wo[k] ~= v then
        wo[k] = v
      end
    end
    local buf = api.nvim_win_get_buf(win)
    if package.loaded.ibl and not vim.b[buf].valerie_ibl_off then
      vim.b[buf].valerie_ibl_off = true
      pcall(function() require('ibl').setup_buffer(buf, { enabled = false }) end)
    end
  elseif vim.w[win].valerie_wo then
    for k, v in pairs(vim.w[win].valerie_wo) do
      pcall(function() wo[k] = v end)
    end
    vim.w[win].valerie_wo = nil
  end
end

local function apply_tab()
  for _, w in ipairs(normal_wins(0)) do
    apply(w)
  end
end

local function hunks(buf)
  if not package.loaded.gitsigns then
    return {}
  end
  local ok, hs = pcall(require('gitsigns').get_hunks, buf)
  local out = {}
  for _, h in ipairs(ok and type(hs) == 'table' and hs or {}) do
    local a = h.added or {}
    out[#out + 1] = { a.start or 0, a.count or 0, h.type or 'change' }
  end
  return out
end

local function diags(buf)
  local out = {}
  for _, d in ipairs(vim.diagnostic.get(buf)) do
    if #out >= 400 then
      break
    end
    out[#out + 1] = { d.lnum + 1, d.col or 0, (d.end_lnum or d.lnum) + 1, d.end_col or d.col or 0,
      d.severity or 1, d.message or '', d.source or '', d.code and tostring(d.code) or '' }
  end
  return out
end

local function folds(top, bot)
  local out, l = {}, top
  while l <= bot do
    local e = vim.fn.foldclosedend(l)
    if e ~= -1 then
      out[#out + 1] = { vim.fn.foldclosed(l), e }
      l = e + 1
    else
      l = l + 1
    end
  end
  return out
end

local SCOPE = { 'function', 'method', 'impl', 'class', 'struct', 'enum', 'trait', 'mod_item',
  'module', 'interface', 'namespace', 'union', 'macro_definition' }
local SKIP = { pub = true, ['local'] = true, async = true, export = true, unsafe = true,
  default = true, static = true, const = true, extern = true }

local function scope_kw(node)
  for child in node:iter_children() do
    local t = child:type()
    if not child:named() and t:match '^%a+$' and not SKIP[t] then
      return t
    end
  end
  return ''
end

-- treesitter scopes around the cursor, outermost first
local function crumbs(buf, win)
  local cur = api.nvim_win_get_cursor(win)
  local ok, node = pcall(vim.treesitter.get_node,
    { bufnr = buf, pos = { cur[1] - 1, cur[2] }, ignore_injections = true })
  local out = {}
  while ok and node do
    local t = node:type()
    for _, s in ipairs(SCOPE) do
      if t:find(s, 1, true) and not t:find('call', 1, true) and not t:find('parameter', 1, true) then
        local name = (node:field 'name' or {})[1] or (node:field 'type' or {})[1]
        if name then
          local text = vim.treesitter.get_node_text(name, buf):gsub('%s+', ' ')
          table.insert(out, 1, { scope_kw(node), text:sub(1, 48) })
        end
        break
      end
    end
    node = node:parent()
  end
  return out
end

local function colors()
  local function fg(...)
    for _, n in ipairs { ... } do
      local ok, h = pcall(api.nvim_get_hl, 0, { name = n, link = false })
      if ok and h and h.fg then
        return h.fg
      end
    end
    return -1
  end
  return { kw = fg('@keyword', 'Keyword', 'Statement'), fn = fg('@function', 'Function'),
    ty = fg('@type', 'Type') }
end

local function payload()
  local win = api.nvim_get_current_win()
  if api.nvim_win_get_config(win).relative ~= '' then
    return nil
  end
  local buf = api.nvim_win_get_buf(win)
  local st = { native = is_native(win), win = win }
  if vim.bo[buf].buftype == '' then
    st.diags = diags(buf)
  end
  if st.native then
    st.sw = vim.fn.shiftwidth()
    st.leftcol = vim.fn.winsaveview().leftcol or 0
    st.hunks = hunks(buf)
    st.folds = folds(vim.fn.line 'w0', vim.fn.line 'w$')
    st.crumbs = crumbs(buf, win)
    st.colors = colors()
  end
  return st
end

local pending = false
local function push()
  if pending then
    return
  end
  pending = true
  vim.defer_fn(function()
    pending = false
    local c = vim.diagnostic.config() or {}
    if c.virtual_text or c.virtual_lines or c.signs then
      vim.diagnostic.config { virtual_text = false, virtual_lines = false, signs = false }
    end
    local ok, st = pcall(payload)
    if ok and st then
      vim.rpcnotify(0, 'valerie_editor', st)
    end
  end, 8)
end

-- the app draws the diagnostics (the card); nvim keeps the underline, in the app's colours
local UNDER = {
  dark = { Error = '#e38b96', Warn = '#e6c27a', Info = '#8fb2db', Hint = '#71717a' },
  light = { Error = '#B03E45', Warn = '#9A7408', Info = '#2F65A7', Hint = '#86868B' },
}
local function underline_hl()
  for k, c in pairs(UNDER[vim.o.background] or UNDER.dark) do
    api.nvim_set_hl(0, 'DiagnosticUnderline' .. k, { undercurl = true, sp = c })
  end
end

api.nvim_create_autocmd({ 'BufWinEnter', 'WinNew', 'WinClosed', 'TabEnter', 'FileType', 'VimEnter' },
  { group = group, callback = function() vim.schedule(function() apply_tab(); push() end) end })
api.nvim_create_autocmd('OptionSet', {
  group = group,
  pattern = { 'number', 'relativenumber', 'signcolumn', 'cursorline', 'statuscolumn', 'foldcolumn' },
  callback = function()
    local win = api.nvim_get_current_win()
    if is_native(win) then
      vim.schedule(function() apply(win) end)
    end
  end,
})
api.nvim_create_autocmd({ 'BufEnter', 'WinEnter', 'WinScrolled', 'CursorMoved', 'CursorMovedI',
  'TextChanged', 'TextChangedI', 'InsertEnter', 'InsertLeave', 'DiagnosticChanged', 'VimResized',
  'LspAttach', 'BufWritePost' }, { group = group, callback = push })
api.nvim_create_autocmd('User', { group = group, pattern = 'GitSignsUpdate', callback = push })
api.nvim_create_autocmd('ColorScheme', { group = group, callback = function() underline_hl(); push() end })
api.nvim_create_autocmd('OptionSet', { group = group, pattern = 'background',
  callback = function() vim.schedule(underline_hl); push() end })
underline_hl()
apply_tab()
push()
