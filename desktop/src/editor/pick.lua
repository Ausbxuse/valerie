-- The picker's nvim rows (iter-864's valerie.pickers data sources): `valerie_pick(kind)` answers
-- with `rpcnotify(0, 'valerie_pick', kind, rows)`: the buffer's lines, its LSP symbols (when the
-- server answers), the diagnostics, the normal-mode keymaps, the help tags.
local api = vim.api

local function rel(name)
  return name ~= '' and vim.fn.fnamemodify(name, ':~:.') or ''
end

local function lines_around(buf, line)
  local first = math.max(line - 4, 0)
  return first + 1, api.nvim_buf_get_lines(buf, first, line + 12, false)
end

local rows = {}

function rows.lines(buf)
  return api.nvim_buf_get_lines(buf, 0, -1, false)
end

function rows.keymaps(buf)
  local out, seen = {}, {}
  local function add(maps)
    for _, m in ipairs(maps) do
      local lhs = vim.fn.keytrans(m.lhsraw or m.lhs)
      if not seen[lhs] and not lhs:match('^<Plug>') and not lhs:match('^<SNR>') then
        seen[lhs] = true
        local what = (m.desc and m.desc ~= '') and m.desc or m.rhs
        if (what == nil or what == '') and m.callback then
          what = '<Lua function>'
        end
        out[#out + 1] = { lhs, what or '' }
      end
    end
  end
  add(api.nvim_buf_get_keymap(buf, 'n'))
  add(api.nvim_get_keymap('n'))
  table.sort(out, function(a, b) return a[1] < b[1] end)
  return out
end

function rows.help()
  local out, seen = {}, {}
  for _, f in ipairs(api.nvim_get_runtime_file('doc/tags', true)) do
    local ok, it = pcall(io.lines, f)
    if ok then
      for l in it do
        local tag = l:match('^([^\t]+)\t')
        if tag and not seen[tag] and tag ~= '!_TAG_FILE_ENCODING' then
          seen[tag] = true
          out[#out + 1] = tag
        end
      end
    end
  end
  return out
end

local sev = { 'E', 'W', 'I', 'H' }

function rows.diagnostics()
  local out, all = {}, vim.diagnostic.get(nil)
  local function name(d)
    return api.nvim_buf_is_valid(d.bufnr) and api.nvim_buf_get_name(d.bufnr) or ''
  end
  table.sort(all, function(a, b)
    if a.severity ~= b.severity then return a.severity < b.severity end
    if name(a) ~= name(b) then return name(a) < name(b) end
    return a.lnum < b.lnum
  end)
  for _, d in ipairs(all) do
    local first, ctx = 0, {}
    if api.nvim_buf_is_valid(d.bufnr) then
      first, ctx = lines_around(d.bufnr, d.lnum)
    end
    out[#out + 1] = { sev[d.severity] or 'E', name(d), rel(name(d)), d.lnum + 1, d.col + 1,
      ((d.message or ''):gsub('\n.*', '')), d.source or '', first, ctx }
  end
  return out
end

-- answered later: the language server may take a while
local function symbols(buf)
  local method = 'textDocument/documentSymbol'
  if #vim.lsp.get_clients({ bufnr = buf, method = method }) == 0 then
    return vim.rpcnotify(0, 'valerie_pick', 'symbols', {}, rows.lines(buf))
  end
  local kinds = vim.lsp.protocol.SymbolKind
  local params = { textDocument = vim.lsp.util.make_text_document_params(buf) }
  vim.lsp.buf_request_all(buf, method, params, function(results)
    local items = {}
    local function walk(list, depth)
      for _, s in ipairs(list or {}) do
        local r = s.selectionRange or s.range or (s.location and s.location.range)
        if r then
          items[#items + 1] = { s.name, kinds[s.kind] or tostring(s.kind), r.start.line + 1, depth }
        end
        walk(s.children, depth + 1)
      end
    end
    for _, r in pairs(results or {}) do
      walk(r.result, 0)
    end
    table.sort(items, function(a, b) return a[3] < b[3] end)
    vim.rpcnotify(0, 'valerie_pick', 'symbols', items, rows.lines(buf))
  end)
end

function _G.valerie_pick(kind)
  local buf = api.nvim_get_current_buf()
  if kind == 'symbols' then
    return symbols(buf)
  end
  local f = rows[kind]
  if f then
    vim.rpcnotify(0, 'valerie_pick', kind, f(buf))
  end
end

-- the place a row names, in the shown window: the line (the first non-blank), centred
function _G.valerie_pick_line(line, col)
  vim.cmd("normal! m'")
  line = math.min(line, api.nvim_buf_line_count(0))
  local text = api.nvim_buf_get_lines(0, line - 1, line, false)[1] or ''
  local c = col > 0 and math.min(col - 1, math.max(#text - 1, 0)) or math.max((text:find('%S') or 1) - 1, 0)
  pcall(api.nvim_win_set_cursor, 0, { line, c })
  vim.cmd('normal! zz')
end

-- Resolve buffer-relative matches before opening the quickfix split.
function _G.valerie_quickfix(rows)
  local buf, items = api.nvim_get_current_buf(), {}
  for _, row in ipairs(rows) do
    local entry = { lnum = row[2], col = row[3], text = row[4] }
    if row[1] == '' then entry.bufnr = buf else entry.filename = row[1] end
    items[#items + 1] = entry
  end
  if #items > 0 then
    vim.fn.setqflist({}, ' ', { title = 'Valerie picker', items = items })
    vim.cmd('copen')
  end
end
