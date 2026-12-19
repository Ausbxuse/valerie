-- A file changed on disk by another program (an agent, sync) reloads into its buffer at once.
-- Event-driven: each loaded file's folder is watched (libuv fs_event, so a write by rename is
-- seen too) and the change runs `checktime` on its buffer; 'autoread' then reloads it. A buffer
-- with unsaved edits keeps them, and a message says the file on disk is newer.
local api, uv = vim.api, vim.uv or vim.loop
vim.o.autoread = true
local watchers = {}

local function stop(buf)
  local w = watchers[buf]
  watchers[buf] = nil
  for _, h in ipairs(w and { w.handle, w.timer } or {}) do
    if not h:is_closing() then
      h:stop()
      h:close()
    end
  end
end

local function check(buf)
  if api.nvim_buf_is_valid(buf) and api.nvim_buf_is_loaded(buf) then
    pcall(vim.cmd, 'silent! checktime ' .. buf)
  end
end

local function watch(buf)
  if not api.nvim_buf_is_valid(buf) or vim.bo[buf].buftype ~= '' then
    return
  end
  local path = api.nvim_buf_get_name(buf)
  if path == '' or vim.fn.filereadable(path) == 0 then
    return stop(buf)
  end
  if watchers[buf] and watchers[buf].path == path then
    return
  end
  stop(buf)
  local handle, timer = uv.new_fs_event(), uv.new_timer()
  local name = vim.fs.basename(path)
  local ok = handle:start(vim.fs.dirname(path), {}, function(err, fname)
    if not err and (fname == nil or fname == name) then
      timer:stop()
      timer:start(30, 0, vim.schedule_wrap(function() check(buf) end))
    end
  end)
  if ok ~= 0 then
    handle:close()
    timer:close()
    return
  end
  watchers[buf] = { handle = handle, timer = timer, path = path }
end

local g = api.nvim_create_augroup('valerie_autoreload', {})
api.nvim_create_autocmd({ 'BufReadPost', 'BufWritePost', 'BufFilePost', 'BufEnter' },
  { group = g, callback = function(ev) watch(ev.buf) end })
api.nvim_create_autocmd({ 'BufUnload', 'BufWipeout' },
  { group = g, callback = function(ev) stop(ev.buf) end })
api.nvim_create_autocmd('FileChangedShell', { group = g, callback = function(ev)
  if not vim.bo[ev.buf].modified then
    vim.v.fcs_choice = 'reload'
    return
  end
  vim.v.fcs_choice = ''
  local name = vim.fn.fnamemodify(api.nvim_buf_get_name(ev.buf), ':t')
  vim.schedule(function()
    api.nvim_echo({ { name .. ' changed on disk; your unsaved edits are kept (:e! loads the new one, :w keeps yours)', 'WarningMsg' } }, true, {})
  end)
end })
api.nvim_create_autocmd('FocusGained', { group = g, callback = function()
  check(api.nvim_get_current_buf())
end })
for _, b in ipairs(api.nvim_list_bufs()) do
  if api.nvim_buf_is_loaded(b) then
    watch(b)
  end
end
