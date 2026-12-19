-- A note's media keys (iter-864's valerie_markdown.lua): `p` (the unnamed or `+` register) and
-- insert-mode <C-v> with a picture on the clipboard save it beside the note as
-- `assets/<note>-<n>.<ext>` and embed it; Enter on a line that is one embed opens it in the
-- viewer, or plays or pauses a recording in place. Off those, the user's own map of the key runs.
local api = vim.api

local function chan()
  for _, c in ipairs(api.nvim_list_chans()) do
    if c.mode == 'rpc' and c.stream == 'stdio' then return c.id end
  end
end

-- `![](target)`, a target with spaces or brackets in `<…>`
local function embed(target)
  return target:find('[ ()]') and '![](<' .. target .. '>)' or '![](' .. target .. ')'
end

-- `assets/<stem>-<n>.<ext>` from the note's folder: the first `n` not taken; the stem's spaces
-- made dashes
function _G.valerie_asset_name(note, ext)
  local dir = vim.fs.dirname(note)
  local stem = vim.fn.fnamemodify(note, ':t:r'):gsub('%s', '-')
  local n = 1
  while vim.uv.fs_stat(dir .. '/assets/' .. stem .. '-' .. n .. '.' .. ext) do n = n + 1 end
  return 'assets/' .. stem .. '-' .. n .. '.' .. ext
end

-- The clipboard's picture saved beside the note and embedded below the cursor (`inline`: at it);
-- its target, or nil when the clipboard holds none
local function paste_picture(inline)
  local note, c = api.nvim_buf_get_name(0), chan()
  if note == '' or not c then return nil end
  local ok, got = pcall(vim.rpcrequest, c, 'valerie_clipboard_image')
  if not ok or type(got) ~= 'table' or type(got[1]) ~= 'string' then return nil end
  local rel = valerie_asset_name(note, got[2] or 'png')
  local path = vim.fs.dirname(note) .. '/' .. rel
  vim.fn.mkdir(vim.fs.dirname(path), 'p')
  -- 'wx': two pastes at once never write one file
  local fd = vim.uv.fs_open(path, 'wx', 420)
  if not fd then return nil end
  vim.uv.fs_write(fd, got[1])
  vim.uv.fs_close(fd)
  -- an <expr> map may not edit: the text goes in after it returns
  vim.schedule(function()
    api.nvim_put({ embed(rel) }, inline and 'c' or 'l', not inline, true)
    api.nvim_echo({ { 'pasted picture → ' .. rel } }, false, {})
  end)
  return rel
end

local media = {
  pdf = 'open', mp4 = 'open', m4v = 'open', webm = 'open', mkv = 'open', mov = 'open',
  avi = 'open', ogv = 'open', png = 'open', jpg = 'open', jpeg = 'open', gif = 'open',
  webp = 'open', svg = 'open', mp3 = 'play', m4a = 'play', aac = 'play', flac = 'play',
  wav = 'play', ogg = 'play', oga = 'play', opus = 'play',
}

-- Enter on a line that is one embed of a file here: the viewer opens it, or a recording plays
local function open_embed()
  local target = api.nvim_get_current_line():match('^%s*!%[.-%]%(<?(.-)>?%)%s*$')
  local ask = target and media[(target:match('%.(%w+)$') or ''):lower()]
  if not ask or target:match('^%a[%w+.-]*://') then return false end
  local path = target:sub(1, 1) == '/' and target or vim.fn.expand('%:p:h') .. '/' .. target
  vim.rpcnotify(0, ask == 'play' and 'valerie_play' or 'valerie_open', vim.fs.normalize(path))
  return true
end

local keys = {
  { 'n', '<CR>', function() return open_embed() end, 'Open the embedded media (valerie)' },
  { 'n', 'p', function()
    return (vim.v.register == '"' or vim.v.register == '+') and paste_picture() ~= nil
  end, 'Paste (a clipboard picture as a file) (valerie)' },
  { 'i', '<C-v>', function() return paste_picture(true) ~= nil end,
    'Paste a clipboard picture as a file (valerie)' },
}

-- the user's own map of `lhs` (else the key itself), as an <expr> map's answer
local function fallback(own, lhs)
  if not own then return vim.keycode(lhs) end
  if own.callback then
    if own.expr == 1 then return own.callback() or '' end
    vim.schedule(own.callback)
    return ''
  end
  if own.expr == 1 then return api.nvim_eval(own.rhs) end
  return vim.keycode(own.rhs or '')
end

local function note_keys(buf)
  for _, k in ipairs(keys) do
    local mode, lhs, ours, desc = k[1], k[2], k[3], k[4]
    local old = vim.fn.maparg(lhs, mode, false, true)
    local own = type(old) == 'table' and old.lhs ~= nil and old or nil
    if not (own and own.desc == desc) then
      vim.keymap.set(mode, lhs, function()
        return ours() and '' or fallback(own, lhs)
      end, { buffer = buf, expr = true, desc = desc, replace_keycodes = false })
    end
  end
end

-- after the user's own FileType and BufEnter maps (his <CR> toggles a task box), which ours wrap
api.nvim_create_autocmd({ 'FileType', 'BufEnter' }, {
  callback = function(ev)
    local function install()
      if api.nvim_buf_is_valid(ev.buf) and vim.bo[ev.buf].filetype == 'markdown' then
        api.nvim_buf_call(ev.buf, function() note_keys(ev.buf) end)
      end
    end
    install()
    vim.schedule(install)
  end,
})
for _, b in ipairs(api.nvim_list_bufs()) do
  if vim.bo[b].filetype == 'markdown' then api.nvim_buf_call(b, function() note_keys(b) end) end
end
