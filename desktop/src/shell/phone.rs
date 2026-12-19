//! Sending to the phone from the window (iter-864 ui/phone.rs `phone_action`): the selection, the
//! clipboard or the focused column's file, from the palette; "sending …", then where it went, in
//! the system bar.

use std::path::PathBuf;

use gpui::{App, ClipboardItem, Context};

use super::super::keymap::Action;
use super::super::view::Shell;
use crate::term::link::this_machine;
use crate::to_device;

/// Who it goes to: the phone, as `valerie send` sends by default.
const PHONE: &str = "phone";

impl Shell {
    /// `phone.send_selection`, `phone.send_clipboard` or `phone.send_file`.
    pub(in crate::shell) fn phone_action(&mut self, action: Action, cx: &mut Context<Self>) {
        let text = |item: Option<ClipboardItem>| {
            let text = item.and_then(|i| i.text());
            text.filter(|t| !t.trim().is_empty())
        };
        match action {
            Action::PhoneSelection => match text(cx.read_from_primary()) {
                Some(t) => self.send_to_phone(Sending::Text(t), cx),
                None => self.note("nothing is selected".into(), cx),
            },
            Action::PhoneClipboard => match text(cx.read_from_clipboard()) {
                Some(t) => self.send_to_phone(Sending::Text(t), cx),
                None => self.note("no text on the clipboard".into(), cx),
            },
            _ => match self.column_file(cx) {
                Some(path) => self.send_to_phone(Sending::File(path), cx),
                None => self.note("this column shows no file".into(), cx),
            },
        }
    }

    /// The focused column's file on this machine: the editor's buffer (over a terminal too), or
    /// the PDF viewer's.
    fn column_file(&self, cx: &App) -> Option<PathBuf> {
        let focused = self.strip.focused();
        let edited = self.shown_editor(cx).filter(|(id, _)| *id == focused);
        // (An editor on this machine by its name too: a window of an agent here.)
        let here = |host: &Option<String>| host.as_ref().is_none_or(|h| *h == this_machine());
        let edited = edited.filter(|(_, e)| here(&e.read(cx).host));
        let file = match (edited, &self.viewer) {
            (Some((_, editor)), _) => super::super::files::shown_file(editor.read(cx))?,
            (None, Some((id, _, file))) if *id == focused => file.clone(),
            _ => return None,
        };
        let path = PathBuf::from(file);
        path.is_file().then_some(path)
    }

    fn send_to_phone(&mut self, what: Sending, cx: &mut Context<Self>) {
        let name = what.name();
        self.note(format!("sending {name}…"), cx);
        let job = cx.background_executor().spawn(async move {
            match what {
                Sending::Text(text) => to_device::text(text, PHONE),
                Sending::File(path) => to_device::file(&path, PHONE),
            }
        });
        cx.spawn(async move |this, cx| {
            let sent = job.await;
            let _ = this.update(cx, |this, cx| {
                let words = match sent {
                    Ok(_) => format!("→ phone \u{203a} {name}"),
                    Err(why) => format!("not sent: {why}"),
                };
                this.note(words, cx);
            });
        })
        .detach();
    }
}

/// What goes to the phone.
enum Sending {
    Text(String),
    File(PathBuf),
}

impl Sending {
    /// As the note names it: a text's first line (cut short), a file's name.
    fn name(&self) -> String {
        match self {
            Sending::Text(t) => {
                let line = t.trim().lines().next().unwrap_or_default();
                let short: String = line.chars().take(40).collect();
                let more = line.chars().count() > 40 || t.trim().lines().nth(1).is_some();
                format!("\"{short}{}\"", if more { "…" } else { "" })
            }
            Sending::File(p) => p.file_name().unwrap_or_default().to_string_lossy().into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Sending;

    #[test]
    fn a_note_names_a_texts_first_line_or_a_files_name() {
        let text = |t: &str| Sending::Text(t.into()).name();
        assert_eq!(text("  hello  "), "\"hello\"");
        assert_eq!(text("one\ntwo"), "\"one…\"");
        assert_eq!(text(&"x".repeat(50)), format!("\"{}…\"", "x".repeat(40)));
        let file = Sending::File("/tmp/fig.pdf".into()).name();
        assert_eq!(file, "fig.pdf");
    }
}
