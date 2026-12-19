-- Inline AI edit (iter-864's `:'<,'>AI`, thin): visual `Ctrl-k` puts `:'<,'>AI ` on the
-- command line, normal `Ctrl-k` the line (a note's paragraph); the instruction and the lines
-- go to a one-shot agent (`claude -p`, no tools, no hooks, not saved; `VALERIE_EDIT_COMMAND`
-- runs any command instead, the prompt on its stdin). Its answer's first fenced block replaces
-- the lines in one undo step (`u` takes it back), the new lines lit until the next edit.
local api = vim.api
local ns = api.nvim_create_namespace('valerie_ai')

local function agent()
  local cmd = os.getenv('VALERIE_EDIT_COMMAND')
  if cmd and cmd ~= '' then
    return { vim.o.shell, vim.o.shellcmdflag, cmd }
  end
  local c = { 'claude', '-p', '--no-session-persistence', '--tools', '', '--strict-mcp-config' }
  vim.list_extend(c, { '--settings', '{"disableAllHooks":true}' })
  local model = os.getenv('VALERIE_EDIT_MODEL')
  if model and model ~= '' then
    vim.list_extend(c, { '--model', model })
  end
  return c
end

local function prompt(buf, first, last, ask)
  local lines = api.nvim_buf_get_lines(buf, first - 1, last, false)
  local before = api.nvim_buf_get_lines(buf, math.max(0, first - 41), first - 1, false)
  local after = api.nvim_buf_get_lines(buf, last, last + 40, false)
  local ft = vim.bo[buf].filetype
  local p = {
    ('You are editing lines %d-%d of %s (%s).'):format(first, last, vim.fn.expand('%:.'), ft),
    'Rewrite only those lines as the instruction says. Answer with the replacement lines and',
    'nothing else, in one code block fenced with ~~~~; keep the indentation and style.',
    '', 'Instruction: ' .. ask, '', 'Context before (do not repeat it):', '~~~~',
  }
  vim.list_extend(p, before)
  vim.list_extend(p, { '~~~~', 'The lines to rewrite:', '~~~~' .. ft })
  vim.list_extend(p, lines)
  vim.list_extend(p, { '~~~~', 'Context after (do not repeat it):', '~~~~' })
  vim.list_extend(p, after)
  return table.concat(p, '\n') .. '\n~~~~\n'
end

-- the answer's first fenced block (``` or ~~~), else the whole answer
local function block(text)
  local out, inside = {}, nil
  for line in (text .. '\n'):gmatch('(.-)\n') do
    local fence = line:match('^%s*([`~][`~][`~]+)')
    if inside and fence and fence:sub(1, 1) == inside then
      return out
    elseif inside then
      out[#out + 1] = line
    elseif fence then
      inside = fence:sub(1, 1)
    end
  end
  return inside and out or vim.split(vim.trim(text), '\n')
end

local function put(buf, first, last, lines)
  if not api.nvim_buf_is_valid(buf) then
    return
  end
  api.nvim_buf_set_lines(buf, first - 1, last, false, lines)
  for i = 0, #lines - 1 do
    api.nvim_buf_set_extmark(buf, ns, first - 1 + i, 0, { line_hl_group = 'DiffAdd' })
  end
  api.nvim_create_autocmd({ 'TextChanged', 'TextChangedI', 'InsertEnter' }, {
    buffer = buf,
    once = true,
    callback = function() api.nvim_buf_clear_namespace(buf, ns, 0, -1) end,
  })
end

local function run(buf, first, last, ask)
  if vim.trim(ask) == '' then
    return
  end
  local ok, err = pcall(vim.system, agent(), { stdin = prompt(buf, first, last, ask), text = true }, function(r)
    vim.schedule(function()
      if r.code ~= 0 or vim.trim(r.stdout or '') == '' then
        return vim.notify('AI: ' .. vim.trim((r.stderr or '') .. ' (exit ' .. r.code .. ')'), vim.log.levels.WARN)
      end
      put(buf, first, last, block(r.stdout))
    end)
  end)
  if not ok then
    vim.notify('AI: ' .. tostring(err), vim.log.levels.WARN)
  end
end

api.nvim_create_user_command('AI', function(o)
  run(api.nvim_get_current_buf(), o.line1, o.line2, o.args)
end, { range = true, nargs = '*', desc = 'Rewrite the range as the instruction says (valerie)' })
vim.keymap.set('x', '<C-k>', ':AI ', { desc = 'AI edit on the selection (valerie)' })
vim.keymap.set('n', '<C-k>', function()
  return (vim.bo.filetype == 'markdown' or vim.bo.filetype == 'text') and 'vip:AI ' or ':AI '
end, { expr = true, desc = 'AI edit on this line or paragraph (valerie)' })
