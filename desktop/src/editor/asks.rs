//! What the editor's keys ask of the app (asks.lua: `ga`/`gA`, `gx`, `g?`; leader.lua: `<leader>ff`/`fr`…, `-`; pick.lua's rows): nvim's messages read into `Ask`s the view emits for the shell, and a hand-off's typeahead (keytrans() keys) as the overlay's keys.

use gpui::Context;
use rmpv::Value;

use super::rpc::In;
use super::view::EditorView;

/// The overlay a key hands the keyboard to.
#[derive(Clone, Debug, PartialEq)]
pub enum Overlay {
    Files,
    /// The grep, for this regex when the word under the cursor was asked for.
    Grep(String),
    /// The recent files, in order.
    Recent(Recent),
    /// The files column, at this file (selected) or folder.
    Pane(String),
    /// Another of the picker's scopes, by pick.lua's name (`lines`, `symbols`, `buffers`…).
    Scope(String),
}

/// The files an nvim knows as recent: this session's, then those before it, and its folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recent {
    pub cwd: String,
    pub session: Vec<String>,
    pub before: Vec<String>,
    /// The one shown, which is no row.
    pub shown: String,
}

/// What the editor asks of the shell.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// `ga`/`gA`: lines `first..=last` of `file` for the window's agent's composer, opened with `compose`.
    Context {
        file: String,
        first: u32,
        last: u32,
        text: String,
        compose: bool,
    },
    /// `gx`: a URL, or a file's whole path on nvim's machine.
    Open(String),
    Forward(String, String, usize, usize),
    /// A hand-off: the overlay takes the keyboard, then `EditorView::handed(reply)` lets nvim go on.
    Overlay(Overlay, Vec<String>, Value),
    /// The keys typed while nvim waited for the hand-off: the overlay's now.
    Typeahead(Vec<String>),
    /// `g?`: the keys panel.
    Keys,
    /// Alt-h/j/k/l (the letter) found no split that way: the app's column or window is next.
    Edge(String),
    /// pick.lua's rows of a picker scope (`valerie_pick`: its name, then its rows).
    Rows(String, Vec<Value>),
}

impl gpui::EventEmitter<Ask> for EditorView {}

/// One of nvim's messages as an `Ask`, or the message back when it is something else.
pub fn read(msg: In) -> Result<Ask, In> {
    match &msg {
        In::Notify(m, args) if m == "valerie_agent_context" => context(args).ok_or(msg),
        In::Notify(m, args) if m == "valerie_open" => match args.first().and_then(Value::as_str) {
            Some(t) => Ok(Ask::Open(t.to_owned())),
            None => Err(msg),
        },
        In::Notify(m, args) if m == "valerie_forward" => {
            let parse = || {
                Some(Ask::Forward(
                    args.first()?.as_str()?.into(),
                    args.get(1)?.as_str()?.into(),
                    args.get(2)?.as_u64()? as usize,
                    args.get(3)?.as_u64()? as usize,
                ))
            };
            parse().ok_or(msg)
        }
        In::Notify(m, args) if m == "valerie_typeahead" => {
            Ok(Ask::Typeahead(args.first().map(strs).unwrap_or_default()))
        }
        In::Notify(m, _) if m == "valerie_keys" => Ok(Ask::Keys),
        In::Notify(m, args) if m == "valerie_edge" => match args.first().and_then(Value::as_str) {
            Some(way) => Ok(Ask::Edge(way.to_owned())),
            None => Err(msg),
        },
        In::Notify(m, args) if m == "valerie_pick" => match args.split_first() {
            Some((Value::String(k), rest)) => {
                Ok(Ask::Rows(k.as_str().unwrap_or("").into(), rest.to_vec()))
            }
            _ => Err(msg),
        },
        In::Request(id, m, args) if m == "valerie_overlay" => Ok(overlay(id, args)),
        _ => Err(msg),
    }
}

/// A list of strings in a message (none when it is something else).
fn strs(v: &Value) -> Vec<String> {
    let a = v.as_array().map(Vec::as_slice).unwrap_or_default();
    a.iter()
        .filter_map(|k| k.as_str().map(str::to_owned))
        .collect()
}

/// `valerie_agent_context`'s map: the file, its lines and their text, whether to compose.
fn context(args: &[Value]) -> Option<Ask> {
    let Some(Value::Map(kv)) = args.first() else {
        return None;
    };
    let get = |k: &str| kv.iter().find(|(n, _)| n.as_str() == Some(k)).map(|e| &e.1);
    let s = |k| {
        get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let n = |k| get(k).and_then(Value::as_u64).unwrap_or(1) as u32;
    let compose = get("compose").and_then(Value::as_bool) == Some(true);
    let (file, text) = (s("file"), s("text"));
    Some(Ask::Context {
        file,
        first: n("first"),
        last: n("last"),
        text,
        compose,
    })
}

/// `valerie_overlay`'s request `id`: the sheet it opens and the keys typed ahead.
fn overlay(id: &Value, args: &[Value]) -> Ask {
    let word = args.get(2).and_then(Value::as_str).unwrap_or_default();
    let files = |at: usize| args.get(at).map(strs).unwrap_or_default();
    let kind = match args.first().and_then(Value::as_str) {
        Some("grep") => Overlay::Grep(word.to_owned()),
        Some("pane") => Overlay::Pane(word.to_owned()),
        Some("recent") => Overlay::Recent(Recent {
            cwd: word.to_owned(),
            session: files(3),
            before: files(4),
            shown: args.get(5).and_then(Value::as_str).unwrap_or("").to_owned(),
        }),
        Some("files") | None => Overlay::Files,
        Some(other) => Overlay::Scope(other.to_owned()),
    };
    let ahead = args.get(1).map(strs).unwrap_or_default();
    Ask::Overlay(kind, ahead, id.clone())
}

/// A keytrans() key as the overlay's key name and the text it types: `<Space>` a space, `<lt>`
/// a `<`, `<CR>` Enter, `<BS>` Backspace, `<Esc>` Escape; other named keys are dropped.
pub fn key(k: &str) -> Option<(&'static str, Option<&str>)> {
    Some(match k {
        "<Space>" => ("space", Some(" ")),
        "<lt>" => ("<", Some("<")),
        "<CR>" => ("enter", None),
        "<BS>" => ("backspace", None),
        "<Esc>" => ("escape", None),
        _ if k.starts_with('<') && k.len() > 1 => return None,
        _ => ("", Some(k)),
    })
}

impl EditorView {
    /// Emits the `Ask`s among `batch`; the rest is nvim's for `take`.
    pub(super) fn asks(&mut self, batch: Vec<In>, cx: &mut Context<Self>) -> Vec<In> {
        let mut rest = Vec::with_capacity(batch.len());
        for msg in batch {
            match read(msg) {
                Ok(ask) => cx.emit(ask),
                Err(msg) => rest.push(msg),
            }
        }
        rest
    }

    /// Alt-h/j/k/l with the window split: nvim's split that way, else `Ask::Edge`; false when
    /// there is no split to go to.
    pub fn to_split(&self, way: &str) -> bool {
        let Some(s) = self.session.as_ref() else {
            return false;
        };
        let split = self.screen.wins.split().is_some();
        if split {
            s.nvim.lua("valerie_nav(...)", vec![way.into()]);
        }
        split
    }

    /// The overlay has the keyboard: nvim, waiting in the hand-off, goes on.
    pub fn handed(&self, reply: Value) {
        if let Some(s) = &self.session {
            s.nvim.respond(reply, Ok(Value::Nil));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notify(m: &str, args: Vec<Value>) -> In {
        In::Notify(m.into(), args)
    }

    #[test]
    fn the_keys_messages_become_asks() {
        let ctx = Value::Map(vec![
            ("file".into(), "/n/a.md".into()),
            ("first".into(), 3.into()),
            ("last".into(), 4.into()),
            ("text".into(), "x\ny".into()),
            ("compose".into(), true.into()),
        ]);
        let want = Ask::Context {
            file: "/n/a.md".into(),
            first: 3,
            last: 4,
            text: "x\ny".into(),
            compose: true,
        };
        assert_eq!(
            read(notify("valerie_agent_context", vec![ctx])).ok(),
            Some(want)
        );
        let open = read(notify("valerie_open", vec!["https://x.org".into()]));
        assert_eq!(open.ok(), Some(Ask::Open("https://x.org".into())));
        assert_eq!(read(notify("valerie_keys", vec![])).ok(), Some(Ask::Keys));
        let rows = notify("valerie_pick", vec!["help".into(), Value::Array(vec![])]);
        let want = Ask::Rows("help".into(), vec![Value::Array(vec![])]);
        assert_eq!(read(rows).ok(), Some(want));
        assert!(read(notify("redraw", vec![])).is_err());
        assert!(read(In::Exited).is_err());
    }

    #[test]
    fn the_overlay_requests_become_asks() {
        let ahead = Value::Array(vec!["a".into(), "<Space>".into()]);
        let req = In::Request(
            7.into(),
            "valerie_overlay".into(),
            vec!["grep".into(), ahead],
        );
        let want = Ask::Overlay(
            Overlay::Grep(String::new()),
            vec!["a".into(), "<Space>".into()],
            7.into(),
        );
        assert_eq!(read(req).ok(), Some(want));
        let args = vec!["pane".into(), Value::Array(vec![]), "/n/a.md".into()];
        let req = In::Request(8.into(), "valerie_overlay".into(), args);
        let want = Ask::Overlay(Overlay::Pane("/n/a.md".into()), vec![], 8.into());
        assert_eq!(read(req).ok(), Some(want));
        let list = |f: &str| Value::Array(vec![f.into()]);
        let args = vec![
            "recent".into(),
            list("j"),
            "/n".into(),
            list("/n/a"),
            list("/b"),
        ];
        let want = Recent {
            cwd: "/n".into(),
            session: vec!["/n/a".into()],
            before: vec!["/b".into()],
            shown: String::new(),
        };
        let want = Ask::Overlay(Overlay::Recent(want), vec!["j".into()], 5.into());
        assert_eq!(
            read(In::Request(5.into(), "valerie_overlay".into(), args)).ok(),
            Some(want)
        );
        let req = In::Request(9.into(), "valerie_overlay".into(), vec!["lines".into()]);
        let want = Ask::Overlay(Overlay::Scope("lines".into()), vec![], 9.into());
        assert_eq!(read(req).ok(), Some(want));
    }

    #[test]
    fn typeahead_keys_become_picker_keys() {
        let cases = [
            ("a", Some(("", Some("a")))),
            ("<Space>", Some(("space", Some(" ")))),
            ("<lt>", Some(("<", Some("<")))),
            ("<CR>", Some(("enter", None))),
            ("<C-x>", None),
        ];
        for (k, want) in cases {
            assert_eq!(key(k), want, "{k}");
        }
    }
}
