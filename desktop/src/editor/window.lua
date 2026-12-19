-- How windows sit in the app's column (iter-864's valerie_chrome and valerie_code): nvim keeps
-- no rows for what the app draws itself (status line, command line, ruler, a plugin's winbar),
-- also when a plugin or a colour scheme sets them back; code never wraps in the column. Options
-- of this nvim only, never the user's config.
local g = vim.api.nvim_create_augroup('valerie_window', { clear = true })
local prose = {}
for _, ft in ipairs({ '', 'markdown', 'text', 'gitcommit', 'help', 'rst', 'tex', 'plaintex', 'mail',
  'org', 'norg', 'asciidoc', 'typst' }) do
  prose[ft] = true
end

local function tidy()
  for name, want in pairs({ laststatus = 0, cmdheight = 0, ruler = false, winbar = '' }) do
    if vim.o[name] ~= want then vim.o[name] = want end
  end
  for _, w in ipairs(vim.api.nvim_list_wins()) do
    if vim.api.nvim_win_get_config(w).relative == '' and vim.wo[w].winbar ~= '' then
      vim.api.nvim_set_option_value('winbar', '', { win = w, scope = 'local' })
    end
  end
end

local function nowrap(w)
  local b = vim.api.nvim_win_get_buf(w)
  local ft = vim.bo[b].filetype
  local code = vim.bo[b].buftype == '' and not prose[ft] and not ft:match('^markdown%.')
  if code and vim.api.nvim_win_get_config(w).relative == '' then vim.wo[w][0].wrap = false end
end

-- the app draws a rich note: nvim conceals nothing there, which would parse the note again for
-- every row it measures (30 ms a half page, 64 ms a letter typed at 5000 lines; 2 and 3 without)
function _G.valerie_conceal(w)
  if not vim.api.nvim_win_is_valid(w) then return end
  local b = vim.api.nvim_win_get_buf(w)
  if vim.bo[b].filetype ~= 'markdown' then return end
  local level = vim.b[b].valerie_raw and vim.go.conceallevel or 0
  if vim.wo[w].conceallevel ~= level then vim.wo[w][0].conceallevel = level end
end

vim.api.nvim_create_autocmd(
  { 'SessionLoadPost', 'ColorScheme', 'TabEnter', 'BufWinEnter', 'WinNew', 'WinEnter', 'FileType', 'LspAttach' },
  { group = g, callback = function() vim.schedule(tidy) end })
vim.api.nvim_create_autocmd('OptionSet', { group = g,
  pattern = { 'laststatus', 'cmdheight', 'ruler', 'winbar' },
  callback = function() vim.schedule(tidy) end })
vim.api.nvim_create_autocmd({ 'BufWinEnter', 'FileType', 'WinNew' },
  { group = g, callback = function()
    local w = vim.api.nvim_get_current_win()
    nowrap(w)
    valerie_conceal(w)
    vim.schedule(function() valerie_conceal(w) end)
  end })

-- Alt-h/j/k/l: the split that way, else the app's next column or window
function _G.valerie_nav(dir)
  local to = vim.fn.winnr(dir)
  if to ~= 0 and to ~= vim.fn.winnr() then
    return vim.cmd('wincmd ' .. dir)
  end
  vim.rpcnotify(0, 'valerie_edge', dir)
end
tidy()
vim.tbl_map(nowrap, vim.api.nvim_list_wins())
vim.tbl_map(valerie_conceal, vim.api.nvim_list_wins())
