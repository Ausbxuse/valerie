-- The editor's keys that ask the app (iter-864's valerie_agent, valerie_browser, settings):
-- `ga{motion}`/`gaga`/visual `ga` put the text on the window's agent's composer as a card (`gA`
-- also opens the composer); `gx` opens the URL or file under the cursor; `g?` the keys panel.
local api = vim.api

local function context(first, last, lines, compose)
  local name = api.nvim_buf_get_name(0)
  vim.rpcnotify(0, 'valerie_agent_context', {
    file = name ~= '' and vim.fn.fnamemodify(name, ':p') or '',
    first = first,
    last = last,
    text = table.concat(lines, '\n'),
    compose = compose,
  })
end

local compose_next = false
_G.valerie_agent_op = function(kind)
  local s, e = api.nvim_buf_get_mark(0, '['), api.nvim_buf_get_mark(0, ']')
  local lines
  if kind == 'char' and s[1] == e[1] then
    local ok, r = pcall(vim.fn.getregion, { 0, s[1], s[2] + 1, 0 }, { 0, e[1], e[2] + 1, 0 }, { type = 'v' })
    lines = ok and r or nil
  end
  context(s[1], e[1], lines or api.nvim_buf_get_lines(0, s[1] - 1, e[1], false), compose_next)
end

for lhs, compose in pairs({ ga = false, gA = true }) do
  vim.keymap.set('n', lhs, function()
    compose_next = compose
    vim.o.operatorfunc = 'v:lua.valerie_agent_op'
    return 'g@'
  end, { expr = true, desc = 'Send {motion} to the agent (valerie)' })
  vim.keymap.set('n', lhs .. lhs, function()
    local first = api.nvim_win_get_cursor(0)[1]
    local last = math.min(first + vim.v.count1 - 1, api.nvim_buf_line_count(0))
    context(first, last, api.nvim_buf_get_lines(0, first - 1, last, false), compose)
  end, { desc = 'Send this line to the agent (valerie)' })
  vim.keymap.set('x', lhs, function()
    local a, b = vim.fn.getpos('v'), vim.fn.getpos('.')
    local first, last = math.min(a[2], b[2]), math.max(a[2], b[2])
    local ok, r = pcall(vim.fn.getregion, a, b, { type = vim.fn.mode() })
    api.nvim_feedkeys(vim.keycode('<Esc>'), 'n', false)
    context(first, last, ok and r or api.nvim_buf_get_lines(0, first - 1, last, false), compose)
  end, { desc = 'Send the selection to the agent (valerie)' })
end

-- gx: nvim's URL under the cursor (a Markdown link's too), else the file there, made whole from
-- the buffer's folder or nvim's own
local function open_under()
  local ok, urls = pcall(vim.ui._get_urls)
  local t = ok and type(urls) == 'table' and urls[1] or vim.fn.expand('<cfile>')
  if t == nil or t == '' then
    return
  end
  if not (t:match('^%a[%w+.-]*://') or t:match('^www%.')) then
    local name = vim.fn.expand(t)
    local whole = vim.tbl_map(function(dir)
      return name:match('^/') and name or vim.fs.joinpath(dir, name)
    end, { vim.fn.expand('%:p:h'), vim.fn.getcwd() })
    t = vim.uv.fs_stat(whole[1]) and whole[1] or whole[2]
    if not vim.uv.fs_stat(t) then
      return vim.notify('gx: no file ' .. whole[1], vim.log.levels.WARN)
    end
  end
  vim.rpcnotify(0, 'valerie_open', t)
end
local function map_gx()
  vim.keymap.set('n', 'gx', open_under, { desc = 'Open the URL or file under the cursor (valerie)' })
end
map_gx()
-- nvim sets its own gx after this runs, when it starts on this
vim.api.nvim_create_autocmd('VimEnter', { once = true, callback = map_gx })

vim.keymap.set('n', 'g?', function() vim.rpcnotify(0, 'valerie_keys') end, { desc = 'The keys panel (valerie)' })

-- a PDF, picture or video read into nvim (`:e paper.pdf`) shows in the app's viewer instead, as
-- iter-864's viewers did (its BufReadCmd); the buffer before it stays in the editor
local viewed = { 'pdf', 'png', 'jpg', 'jpeg', 'gif', 'webp', 'svg', 'mp4', 'mkv', 'webm', 'mov', 'avi', 'm4v', 'ogv' }
local pats = {}
for _, e in ipairs(viewed) do
  pats[#pats + 1] = '*.' .. e
  pats[#pats + 1] = '*.' .. e:upper()
end
vim.api.nvim_create_autocmd('BufReadCmd', {
  pattern = pats,
  callback = function(ev)
    vim.rpcnotify(0, 'valerie_open', vim.fn.fnamemodify(ev.match, ':p'))
    vim.schedule(function()
      local alt = vim.fn.bufnr('#')
      if alt > 0 and alt ~= ev.buf and vim.api.nvim_buf_is_valid(alt) then
        vim.cmd('buffer ' .. alt)
      end
      pcall(vim.api.nvim_buf_delete, ev.buf, { force = true })
    end)
  end,
})
