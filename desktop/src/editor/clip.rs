//! nvim's clipboard is the desktop's: the user's providers (OSC 52, wl-copy) can't reach it from `nvim --embed`, so a `g:clipboard` asks the app (`valerie_clipboard_set(reg, lines, regtype)`, `valerie_clipboard_get(reg)`); `+` is the clipboard, `*` the primary selection. `valerie_clipboard_image()` answers the clipboard's picture as `[bytes, extension]` (paste.lua saves it beside the note), nil when it holds none.

use gpui::{App, ClipboardEntry, ClipboardItem, ImageFormat};
use rmpv::Value;

const SET: &str = "valerie_clipboard_set";
const GET: &str = "valerie_clipboard_get";
const IMAGE: &str = "valerie_clipboard_image";

/// The provider, installed after the user's config: a paste of our own yank keeps its
/// regtype (linewise, blockwise) through a per-register cache keyed by the text.
pub const PROVIDER: &str = r#"
local chan, cache = 1, {}
for _, c in ipairs(vim.api.nvim_list_chans()) do
  if c.mode == 'rpc' and c.stream == 'stdio' then chan = c.id end
end
local function encode(lines, regtype)
  local text = table.concat(lines, '\n')
  if regtype == 'V' and lines[#lines] ~= '' then text = text .. '\n' end
  return text
end
local function copy(reg)
  return function(lines, regtype)
    cache[reg] = { lines = vim.deepcopy(lines), regtype = regtype, text = encode(lines, regtype) }
    pcall(vim.rpcrequest, chan, 'valerie_clipboard_set', reg, lines, regtype)
  end
end
local function paste(reg)
  return function()
    local ok, text = pcall(vim.rpcrequest, chan, 'valerie_clipboard_get', reg)
    if not ok or type(text) ~= 'string' then return { {}, 'v' } end
    local hit = cache[reg]
    if hit and hit.text == text then return { vim.deepcopy(hit.lines), hit.regtype } end
    local regtype = 'v'
    if text:sub(-1) == '\n' then text, regtype = text:sub(1, -2), 'V' end
    return { vim.split(text, '\n', { plain = true }), regtype }
  end
end
vim.g.clipboard = {
  name = 'valerie',
  copy = { ['+'] = copy '+', ['*'] = copy '*' },
  paste = { ['+'] = paste '+', ['*'] = paste '*' },
  cache_enabled = 0,
}
vim.cmd 'unlet! g:loaded_clipboard_provider | runtime autoload/provider/clipboard.vim'
"#;

pub fn is_request(method: &str) -> bool {
    method == SET || method == GET || method == IMAGE
}

/// Answers a [`SET`] or [`GET`] request on the desktop's clipboard.
pub fn answer(method: &str, args: &[Value], cx: &mut App) -> Result<Value, String> {
    if method == IMAGE {
        return Ok(picture(cx));
    }
    let primary = match args.first().and_then(Value::as_str) {
        Some("*") => true,
        Some("+" | "\"") | None => false,
        Some(r) => return Err(format!("valerie clipboard: no register {r:?}")),
    };
    if method == SET {
        let lines: Vec<&str> = match args.get(1) {
            Some(Value::Array(a)) => a.iter().map(|l| l.as_str().unwrap_or_default()).collect(),
            _ => return Err("valerie clipboard: set needs lines".into()),
        };
        let regtype = args.get(2).and_then(Value::as_str).unwrap_or_default();
        let item = ClipboardItem::new_string(encode(&lines, regtype));
        if primary {
            cx.write_to_primary(item);
        } else {
            crate::clip::write(item, cx);
        }
        return Ok(Value::Nil);
    }
    let item = if primary {
        cx.read_from_primary()
    } else {
        cx.read_from_clipboard()
    };
    Ok(item.and_then(|i| i.text()).map_or(Value::Nil, Value::from))
}

/// The clipboard's picture as `[bytes, extension]`, or nil.
fn picture(cx: &mut App) -> Value {
    let entries = cx.read_from_clipboard().map(ClipboardItem::into_entries);
    let image = entries.into_iter().flatten().find_map(|e| match e {
        ClipboardEntry::Image(image) => Some(image),
        _ => None,
    });
    image.map_or(Value::Nil, |i| {
        let ext = extension(i.format);
        Value::Array(vec![Value::Binary(i.bytes), ext.into()])
    })
}

/// A picture file's extension for its format (iter-864's).
fn extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Svg => "svg",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Tiff => "tiff",
        ImageFormat::Ico => "ico",
        ImageFormat::Pnm => "pnm",
        _ => "png",
    }
}

/// The register's text as the desktop sees it: nvim already ends a linewise register's lines
/// with an empty one.
pub fn encode(lines: &[&str], regtype: &str) -> String {
    let mut text = lines.join("\n");
    if regtype == "V" && lines.last().is_some_and(|l| !l.is_empty()) {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_as_the_desktop_sees_it() {
        let cases: &[(&[&str], &str, &str)] = &[
            (&["line one", ""], "V", "line one\n"),
            (&["a", "b"], "V", "a\nb\n"),
            (&["word"], "v", "word"),
            (&["ab", "cd", ""], "b", "ab\ncd\n"),
            (&[], "v", ""),
        ];
        for (lines, regtype, want) in cases {
            assert_eq!(encode(lines, regtype), *want, "{lines:?} {regtype}");
        }
    }

    #[test]
    fn only_clipboard_requests_are_answered() {
        assert!(is_request("valerie_clipboard_set") && is_request("valerie_clipboard_get"));
        assert!(is_request("valerie_clipboard_image"));
        assert!(!is_request("valerie_bufs"));
    }
}
