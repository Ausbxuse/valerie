-- The leader maps that open the app's picker or files column (iter-864's valerie.pickers,
-- valerie_yazi, handoff): set over the user's own fzf-lua and yazi.nvim loaders, again once his
-- lazy plugins are in. The keyboard is handed over: nvim waits until the overlay has it, and the
-- keys typed meanwhile follow to it.
local api = vim.api

local function chan()
  for _, ui in ipairs(api.nvim_list_uis()) do
    if ui.chan and ui.chan > 0 then
      return ui.chan
    end
  end
  return 0
end

-- the keys queued behind a map, as keytrans() strings
local function drain()
  local keys = {}
  while #keys < 512 do
    local ok, c = pcall(vim.fn.getcharstr, 0)
    if not ok or c == '' then
      break
    end
    keys[#keys + 1] = vim.fn.keytrans(c)
  end
  return keys
end

local function handoff(kind, ...)
  local ahead = drain()
  if pcall(vim.rpcrequest, chan(), 'valerie_overlay', kind, ahead, ...) then
    vim.rpcnotify(0, 'valerie_typeahead', drain())
  end
end

-- the shown file (a special or unnamed buffer: the working directory), made whole
local function here()
  local name = api.nvim_buf_get_name(0)
  if vim.bo.buftype ~= '' or name == '' or name:find('://', 1, true) then
    return vim.fn.getcwd()
  end
  return vim.fn.fnamemodify(name, ':p')
end

local function pane(path)
  handoff('pane', vim.fn.fnamemodify(path, ':p'))
end

-- this session's files, the last entered or closed first (a `:bd`'d one leaves the buffer list)
local mru = {}
local function touch(buf)
  local name = api.nvim_buf_is_valid(buf) and vim.bo[buf].buftype == '' and api.nvim_buf_get_name(buf) or ''
  if name ~= '' then
    mru = vim.tbl_filter(function(n) return n ~= name end, mru)
    table.insert(mru, 1, name)
  end
end
api.nvim_create_autocmd({ 'BufEnter', 'BufDelete' }, {
  group = api.nvim_create_augroup('valerie_recent', {}),
  callback = function(ev) touch(ev.buf) end,
})

local function recent()
  local shown = api.nvim_buf_get_name(0)
  local function there(list)
    return vim.tbl_filter(function(n) return n ~= shown and vim.uv.fs_stat(n) ~= nil end, list)
  end
  local old = vim.tbl_map(function(n) return vim.fn.expand(n) end, vim.v.oldfiles)
  handoff('recent', vim.fn.getcwd(), there(mru), there(old), shown)
end

-- the word under the cursor as it is, for rg
local function grep(what)
  return function()
    handoff('grep', (vim.fn.expand(what):gsub('[%^%$%.%*%+%?%(%)%[%]{}|\\]', '\\%0')))
  end
end

local maps = {
  ['<leader>v'] = { function()
    local at = api.nvim_win_get_cursor(0)
    local text = table.concat(api.nvim_buf_get_lines(0, 0, -1, false), '\n')
    vim.rpcnotify(0, 'valerie_forward', here(), text, at[1] - 1, at[2])
  end, 'Locate cursor in paper' },
  ['<leader>fr'] = { recent, 'Recent files' },
  ['<leader>fs'] = { grep('<cword>'), 'Grep the word' },
  ['<leader>fS'] = { grep('<cWORD>'), 'Grep the WORD' },
  ['<leader>n'] = { function() pane(vim.fn.getcwd()) end, "Files in nvim's folder" },
}
for _, lhs in ipairs({ '-', '<leader>e', '<leader>N' }) do
  maps[lhs] = { function() pane(here()) end, 'Files at this file' }
end
for lhs, kind in pairs({
  ff = 'files', fg = 'grep', fd = 'diagnostics', fk = 'keymaps', fh = 'help', fa = 'agents',
  b = 'buffers', ['/'] = 'lines', o = 'symbols', im = 'media',
  gg = 'changes', gc = 'commits', gB = 'branches', gz = 'stashes',
}) do
  maps['<leader>' .. lhs] = { function() handoff(kind) end, 'The picker: ' .. kind }
end
local function map()
  for lhs, m in pairs(maps) do
    vim.keymap.set('n', lhs, m[1], { silent = true, desc = m[2] .. ' (valerie)' })
  end
end
map()
api.nvim_create_autocmd({ 'VimEnter', 'User' }, { callback = function(ev)
  if ev.event == 'VimEnter' or ev.match == 'VeryLazy' or ev.match == 'LazyDone' then
    vim.schedule(map)
  end
end })

-- yazi.nvim's own ways in (`:Yazi`, a folder opened with `:e`) go to the files column too
local function patch(m)
  m.yazi = function(_, path) pane(path or here()) end
  m.toggle = function() pane(here()) end
  return m
end
if package.loaded.yazi then
  patch(package.loaded.yazi)
else
  package.preload.yazi = function(name)
    package.preload.yazi = nil
    package.loaded.yazi = nil
    for i = 2, #package.loaders do
      local load = package.loaders[i](name)
      if type(load) == 'function' then
        return patch(load(name))
      end
    end
    error('module yazi not found')
  end
end

-- when line `lnum` is in a pipe table: the table's last line (it goes on to a blank line)
local function table_end(lnum)
  local lines = api.nvim_buf_get_lines(0, 0, -1, false)
  local function full(i) return (lines[i] or ''):find('%S') end
  local top, last = lnum, lnum
  while full(lnum) and full(top - 1) do top = top - 1 end
  for i = top + 1, lnum do
    if lines[i]:find('|') and lines[i]:match('^[%s|:%-]*%-[%s|:%-]*$') and lines[i - 1]:find('|') then
      while full(last + 1) do last = last + 1 end
      return last
    end
  end
end

-- the media picker's Enter: `![](path)` below the cursor (after the whole table in one), the
-- path from the note's folder
function _G.valerie_media(path)
  local dir = vim.fn.expand('%:p:h')
  local target = vim.fs.relpath(dir, path)
  if not target then
    local up = vim.fs.relpath(vim.fs.dirname(dir), path)
    target = up and '../' .. up or vim.fn.fnamemodify(path, ':~')
  end
  local text = target:find('[ ()]') and '![](<' .. target .. '>)' or '![](' .. target .. ')'
  local last = table_end(api.nvim_win_get_cursor(0)[1])
  if not last then
    return api.nvim_put({ text }, 'l', true, true)
  end
  api.nvim_buf_set_lines(0, last, last, true, { '', text })
  api.nvim_win_set_cursor(0, { last + 2, 0 })
end
