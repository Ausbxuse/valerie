//! The editor's scopes as rows (iter-864's pickers.lua parsers): pick.lua's lines, symbols,
//! diagnostics, keymaps and help tags read into items, with the text a symbol's or a
//! diagnostic's preview shows.

use std::path::PathBuf;

use rmpv::Value;

use super::item::{Go, Item, Kind, Tone};

/// A scope's rows and the lines its previews show.
#[derive(Debug, Default, PartialEq)]
pub struct Rows {
    pub items: Vec<Item>,
    /// The buffer's lines (symbols' previews).
    pub lines: Vec<String>,
    /// Each diagnostic's lines around it: (its go, the first line's number, the lines).
    pub around: Vec<(Go, u32, Vec<String>)>,
}

/// The kind pick.lua's scope `name` lists, and back.
pub fn kind_of(name: &str) -> Option<Kind> {
    NAMES.iter().find(|(n, _)| *n == name).map(|e| e.1)
}

pub fn name_of(kind: Kind) -> Option<&'static str> {
    NAMES.iter().find(|(_, k)| *k == kind).map(|e| e.0)
}

const NAMES: [(&str, Kind); 5] = [
    ("lines", Kind::Line),
    ("symbols", Kind::Symbol),
    ("diagnostics", Kind::Diagnostic),
    ("keymaps", Kind::Keymap),
    ("help", Kind::Help),
];

fn list(v: Option<&Value>) -> &[Value] {
    v.and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn text(v: &Value, at: usize) -> String {
    list(Some(v))
        .get(at)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

fn num(v: &Value, at: usize) -> u32 {
    list(Some(v)).get(at).and_then(Value::as_u64).unwrap_or(0) as u32
}

fn strings(v: Option<&Value>) -> Vec<String> {
    let s = |l: &Value| l.as_str().unwrap_or("").to_owned();
    list(v).iter().map(s).collect()
}

/// pick.lua's answer for `kind` (its arguments after the scope's name) as rows.
pub fn rows(kind: Kind, args: &[Value]) -> Rows {
    let (data, more) = (args.first(), args.get(1));
    let mut out = Rows::default();
    match kind {
        Kind::Line => out.items = lines(&strings(data)),
        Kind::Symbol => {
            out.items = list(data).iter().map(symbol).collect();
            out.lines = strings(more);
        }
        Kind::Diagnostic => {
            for d in list(data) {
                let it = diagnostic(d);
                let ctx = list(Some(d)).get(8);
                out.around.push((it.go.clone(), num(d, 7), strings(ctx)));
                out.items.push(it);
            }
        }
        Kind::Keymap => out.items = list(data).iter().map(keymap).collect(),
        Kind::Help => {
            let tag = |t: String| Item::new(Kind::Help, t.clone(), String::new(), Go::Help(t));
            out.items = strings(data).into_iter().map(tag).collect();
        }
        _ => {}
    }
    out
}

/// The buffer's lines as rows, its number at the end; blank lines left out (iter-864's blines).
fn lines(all: &[String]) -> Vec<Item> {
    let row = |(n, l): (usize, &String)| {
        let go = Go::BufLine(n as u32 + 1, 0);
        let mut it = Item::new(Kind::Line, l.trim().to_owned(), String::new(), go);
        it.trail = (n + 1).to_string();
        it
    };
    let kept = all.iter().enumerate().filter(|(_, l)| !l.trim().is_empty());
    kept.map(row).collect()
}

/// `{name, kind, line, depth}`: the name indented by its depth, its kind quiet at the end.
fn symbol(s: &Value) -> Item {
    let depth = num(s, 3).min(8) as usize;
    let label = format!("{}{}", "  ".repeat(depth), text(s, 0));
    let mut it = Item::new(
        Kind::Symbol,
        label,
        String::new(),
        Go::BufLine(num(s, 2), 0),
    );
    it.trail = text(s, 1).to_lowercase();
    it
}

/// `{sev, path, shown path, line, col, message, source, …}`: the message, then where and whose.
fn diagnostic(d: &Value) -> Item {
    let (path, shown, line, col) = (text(d, 1), text(d, 2), num(d, 3).max(1), num(d, 4));
    let shown = if shown.is_empty() {
        "[No Name]"
    } else {
        &shown
    };
    let src = text(d, 6);
    let mut detail = format!("{shown}:{line}:{col}");
    if !src.is_empty() {
        detail.push_str(&format!(" [{src}]"));
    }
    let go = match path.is_empty() {
        true => Go::BufLine(line, col),
        false => Go::Line(PathBuf::from(path), line),
    };
    let sev = text(d, 0);
    let mut it = Item::new(Kind::Diagnostic, text(d, 5), detail, go);
    it.tone = match sev.as_str() {
        "E" => Tone::Error,
        "W" => Tone::Warn,
        _ => Tone::Plain,
    };
    it.trail = sev;
    it
}

/// `{lhs, what}`: the keys, then what they do (the description, else the right-hand side).
fn keymap(m: &Value) -> Item {
    let lhs = text(m, 0);
    Item::new(Kind::Keymap, lhs.clone(), text(m, 1), Go::Keys(lhs))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arr(v: Vec<Value>) -> Value {
        Value::Array(v)
    }

    #[test]
    fn each_scope_reads_into_rows() {
        let lines = arr(vec!["fn main() {".into(), "".into(), "  x()".into()]);
        let r = rows(Kind::Line, std::slice::from_ref(&lines));
        let got: Vec<_> = r.items.iter().map(|i| (i.label.as_str(), &i.go)).collect();
        assert_eq!(
            got,
            [
                ("fn main() {", &Go::BufLine(1, 0)),
                ("x()", &Go::BufLine(3, 0))
            ]
        );
        assert_eq!(r.items[1].trail, "3");
        let sym = arr(vec!["run".into(), "Function".into(), 3.into(), 1.into()]);
        let r = rows(Kind::Symbol, &[arr(vec![sym]), lines]);
        assert_eq!(
            (r.items[0].label.as_str(), r.items[0].trail.as_str()),
            ("  run", "function")
        );
        assert_eq!(r.lines.len(), 3);
        let d = arr(vec![
            "E".into(),
            "/r/a.rs".into(),
            "a.rs".into(),
            4.into(),
            2.into(),
            "bad".into(),
            "rustc".into(),
            2.into(),
            arr(vec!["l2".into()]),
        ]);
        let r = rows(Kind::Diagnostic, &[arr(vec![d])]);
        assert_eq!(r.items[0].detail, "a.rs:4:2 [rustc]");
        assert_eq!(r.items[0].tone, Tone::Error);
        assert_eq!(
            r.around[0],
            (Go::Line("/r/a.rs".into(), 4), 2, vec!["l2".into()])
        );
        let m = arr(vec!["<Space>ff".into(), "Fuzzy files".into()]);
        let r = rows(Kind::Keymap, &[arr(vec![m])]);
        assert_eq!(r.items[0].go, Go::Keys("<Space>ff".into()));
        let r = rows(Kind::Help, &[arr(vec!["'tw'".into()])]);
        assert_eq!(r.items[0].go, Go::Help("'tw'".into()));
        assert_eq!(kind_of("help").and_then(name_of), Some("help"));
    }
}
