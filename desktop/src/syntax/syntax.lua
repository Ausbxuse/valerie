-- reuse: nvim's own highlighting. His FileType autocmds choose treesitter or
-- :syntax for a hidden scratch buffer and his colorscheme colours it; this file
-- only reads the result back for the app's previews (crates/app/src/syntax.rs).
--
-- highlight(name, lines) -> { styles = { {fg, bold, italic}, ... },
--                             lines = { {s0, e0, style0, s1, ...}, ... } }
-- with 0-based byte offsets and 1-based style indices. Lines the parser leaves
-- uncoloured come back as empty lists.
local M = {}

local api = vim.api
local bufs = {} -- filetype -> hidden scratch buffer (his FileType autocmds ran once)

local function scratch(ft)
  local b = bufs[ft]
  if b and api.nvim_buf_is_valid(b) then
    return b
  end
  b = api.nvim_create_buf(false, true) -- unlisted, nofile: no LSP, no session entry
  vim.b[b].valerie_preview = true
  vim.bo[b].undolevels = -1
  vim.bo[b].filetype = ft -- runs his FileType autocmds: vim.treesitter.start() or :syntax
  bufs[ft] = b
  return b
end

-- Paints `group` over bytes [sc, ec) of row r (later paints win, as in a redraw).
local function paint(cells, r, sc, ec, group)
  local row = cells[r]
  if not row then
    return
  end
  for c = sc, ec - 1 do
    row[c] = group
  end
end

local function from_treesitter(b, cells, n)
  local parser = vim.treesitter.get_parser(b)
  parser:parse(true)
  local marks = {}
  parser:for_each_tree(function(tree, ltree)
    local lang = ltree:lang()
    local q = vim.treesitter.query.get(lang, 'highlights')
    if not q then
      return
    end
    for id, node, meta in q:iter_captures(tree:root(), b, 0, n) do
      local cap = q.captures[id]
      if cap:sub(1, 1) ~= '_' and cap ~= 'spell' and cap ~= 'nospell' and cap ~= 'conceal' then
        local m = meta[id] or {}
        local sr, sc, er, ec = node:range()
        if m.range then
          sr, sc, er, ec = unpack(m.range)
        end
        local prio = tonumber(meta.priority or m.priority) or vim.hl.priorities.treesitter
        marks[#marks + 1] = { prio, #marks, sr, sc, er, ec, api.nvim_get_hl_id_by_name('@' .. cap .. '.' .. lang) }
      end
    end
  end)
  table.sort(marks, function(a, z)
    return a[1] < z[1] or (a[1] == z[1] and a[2] < z[2])
  end)
  for _, k in ipairs(marks) do
    local sr, sc, er, ec, g = k[3], k[4], k[5], k[6], k[7]
    for r = sr, math.min(er, n - 1) do
      local len = #cells[r].text
      paint(cells, r, r == sr and sc or 0, r == er and ec or len, g)
    end
  end
end

local function from_syntax(b, cells, n)
  api.nvim_buf_call(b, function()
    local synID = vim.fn.synID
    for r = 0, n - 1 do
      local row = cells[r]
      local text, prev, gap = row.text, nil, nil
      for c = 1, #text do
        if text:byte(c) == 32 then -- blanks take the group around them (fewer synID calls)
          gap = gap or c
        else
          local g = synID(r + 1, c, 1)
          if g > 0 then
            row[c - 1] = g
            if gap and g == prev then
              paint(cells, r, gap - 1, c - 1, g)
            end
          end
          prev, gap = g, nil
        end
      end
    end
  end)
end

function M.highlight(name, lines)
  local ft = vim.filetype.match { filename = name, contents = lines } or ''
  local out = { styles = {}, lines = {} }
  if ft == '' then
    return out
  end
  local b = scratch(ft)
  api.nvim_buf_set_lines(b, 0, -1, false, lines)
  local n = #lines
  local cells = {}
  for r = 0, n - 1 do
    cells[r] = { text = lines[r + 1] }
  end
  if vim.treesitter.highlighter.active[b] then
    from_treesitter(b, cells, n)
  elseif vim.bo[b].syntax ~= '' then
    from_syntax(b, cells, n)
  end
  -- group ids -> his colours (links and @a.b -> @a fallbacks resolved by synIDtrans)
  local style_of = {}
  local function style(g)
    local s = style_of[g]
    if s == nil then
      local h = api.nvim_get_hl(0, { id = vim.fn.synIDtrans(g), link = false })
      if h.fg or h.bold or h.italic then
        local key = string.format('%s:%s:%s', h.fg, h.bold, h.italic)
        s = style_of[key]
        if not s then
          out.styles[#out.styles + 1] = { h.fg or -1, h.bold and true or false, h.italic and true or false }
          s = #out.styles
          style_of[key] = s
        end
      else
        s = false
      end
      style_of[g] = s
    end
    return s
  end
  for r = 0, n - 1 do
    local row, runs = cells[r], {}
    local len = #row.text
    local c = 0
    while c < len do
      local s = row[c] and style(row[c])
      local e = c + 1
      while e < len and (row[e] and style(row[e])) == s do
        e = e + 1
      end
      if s then
        runs[#runs + 1] = c
        runs[#runs + 1] = e
        runs[#runs + 1] = s
      end
      c = e
    end
    out.lines[r + 1] = runs
  end
  return out
end

return M
