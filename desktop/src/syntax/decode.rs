//! nvim's answer `{styles = {{fg, bold, italic}…}, lines = {{s, e, style, …}…}}` (syntax.lua) as highlight runs; ranges out of bounds or off a char boundary are dropped.

use gpui::{FontStyle, FontWeight, HighlightStyle, Hsla, rgb};
use rmpv::Value;

use super::Spans;

fn field<'a>(v: &'a Value, key: &str) -> Option<&'a Vec<Value>> {
    let map = v.as_map()?;
    map.iter()
        .find(|(k, _)| k.as_str() == Some(key))?
        .1
        .as_array()
}

fn style(s: &Value) -> HighlightStyle {
    let s = s.as_array().map(Vec::as_slice).unwrap_or_default();
    let flag = |i: usize| s.get(i).and_then(Value::as_bool).unwrap_or(false);
    let fg = s.first().and_then(Value::as_i64).filter(|c| *c >= 0);
    HighlightStyle {
        color: fg.map(|c| Hsla::from(rgb(c as u32))),
        font_weight: flag(1).then_some(FontWeight::SEMIBOLD),
        font_style: flag(2).then_some(FontStyle::Italic),
        ..Default::default()
    }
}

/// The runs of each of `lines` (empty when nvim had no syntax for them).
pub fn decode(v: &Value, lines: &[String]) -> Vec<Spans> {
    let styles: Vec<HighlightStyle> = field(v, "styles")
        .into_iter()
        .flatten()
        .map(style)
        .collect();
    let Some(rows) = field(v, "lines") else {
        return Vec::new();
    };
    rows.iter()
        .zip(lines)
        .map(|(row, text)| {
            let n = row.as_array().into_iter().flatten();
            let n: Vec<usize> = n.filter_map(Value::as_u64).map(|x| x as usize).collect();
            let (runs, _) = n.as_chunks::<3>();
            runs.iter()
                .filter(|&&[s, e, _]| s < e && e <= text.len())
                .filter(|&&[s, e, _]| text.is_char_boundary(s) && text.is_char_boundary(e))
                .filter_map(|&[s, e, k]| Some((s..e, *styles.get(k.checked_sub(1)?)?)))
                .collect()
        })
        .collect()
}
