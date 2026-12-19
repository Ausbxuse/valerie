//! Who wrote a transcript's text block: the user or agent, or another session
//! (`<cross-session-message from-name="…">…`, its sender named so the thread draws it apart
//! from the user's, iter-864 peermsg). Claude Code's own tags (`<command-name>`,
//! `<system-reminder>`, `<task-notification>`…) are nobody's words and stay unshown.

use std::borrow::Cow;

use valerie_proto::{Message, Role};

const TAG: &str = "cross-session-message";

/// Whether text is Claude Code's own (a tag it writes, nobody's words). The user's words can
/// start with a tag too: what valerie sends with a paste is wrapped in `<pasted_content …>`.
pub fn tagged(text: &str) -> bool {
    text.starts_with('<') && !text.starts_with("<pasted_content")
}

/// The words inside the wrapper Claude Code puts round a pasted message
/// (`<pasted_content id="a471">` … `</pasted_content id="a471">`), and what was typed after it:
/// what was sent, so the thread shows it, a send knows it landed and its images are read out of it.
pub fn unwrap_pasted(text: &str) -> Cow<'_, str> {
    let parts = || {
        let rest = text.trim().strip_prefix("<pasted_content id=\"")?;
        let (id, body) = rest.split_once("\">")?;
        let (inner, after) = body.split_once(&format!("</pasted_content id=\"{id}\">"))?;
        Some((inner.trim(), after.trim()))
    };
    match parts() {
        Some((inner, "")) => Cow::Borrowed(inner),
        Some((inner, after)) => Cow::Owned(format!("{inner}\n\n{after}")),
        None => Cow::Borrowed(text),
    }
}

/// `text` (trimmed, interrupt marks stripped) as a message: said by `role`, or another session's.
pub fn said(role: Role, text: &str) -> Option<Message> {
    let text = unwrap_pasted(text);
    let text: &str = &text;
    match tagged(text) {
        true => message(role, text),
        false => (!text.is_empty()).then(|| Message::said(role, text)),
    }
}

/// `text` as another session's prompt: its sender (`from-name`, else `from`) and its words
/// with the tags stripped; `None` unless a user's text starts with the tag.
fn message(role: Role, text: &str) -> Option<Message> {
    let rest = text.strip_prefix('<')?.strip_prefix(TAG)?;
    if role != Role::User || !rest.starts_with([' ', '>', '\n']) {
        return None;
    }
    let gt = rest.find('>')?;
    let (open, inner) = (&rest[..gt], &rest[gt + 1..]);
    let close = format!("</{TAG}>");
    let body = inner
        .rfind(&close)
        .map_or(inner, |end| &inner[..end])
        .trim();
    let from = attr(open, "from-name").or_else(|| attr(open, "from"));
    (!body.is_empty()).then(|| Message {
        from: from.unwrap_or("another session").to_owned(),
        ..Message::said(Role::User, body)
    })
}

/// Attribute `name`'s value in an opening tag's text.
fn attr<'a>(open: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = open.find(&key)? + key.len();
    let len = open[start..].find('"')?;
    Some(&open[start..start + len]).filter(|v| !v.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peer(text: &str) -> Option<(String, String)> {
        message(Role::User, text).map(|m| (m.from, m.text))
    }

    #[test]
    fn a_message_sent_with_a_paste_is_the_users() {
        let pasted =
            "<pasted_content id=\"a471\">\nthe spinner is slow\n</pasted_content id=\"a471\">";
        assert_eq!(
            said(Role::User, pasted).map(|m| m.text).as_deref(),
            Some("the spinner is slow")
        );
        assert!(said(Role::User, "<command-name>/clear</command-name>").is_none());
        assert!(!tagged(pasted) && tagged("<task-notification>x"));
        let with_image = "<pasted_content id=\"b\">\nlook\n\nAttached images (open these files to view them):\n/a.png\n</pasted_content id=\"b\">";
        let sent = "look\n\nAttached images (open these files to view them):\n/a.png";
        assert_eq!(
            unwrap_pasted(with_image),
            sent,
            "what valerie sent, images and all"
        );
        assert_eq!(
            unwrap_pasted("<pasted_content id=\"x\">half"),
            "<pasted_content id=\"x\">half"
        );
        let then_typed =
            "\n\n<pasted_content id=\"5b21\">\nrestart them\n</pasted_content id=\"5b21\">\n\nk";
        assert_eq!(
            unwrap_pasted(then_typed),
            "restart them\n\nk",
            "a paste, then typed words"
        );
    }

    #[test]
    fn cross_session_prompts_name_their_sender() {
        let cases = [
            (
                "<cross-session-message from=\"uds:/run/x.sock\" from-name=\"nix-config-bf\" \
                 from-mode=\"prompting\">\nThanks. The **guard** rule\n</cross-session-message>",
                Some(("nix-config-bf", "Thanks. The **guard** rule")),
            ),
            (
                "<cross-session-message from=\"lead\">hi</cross-session-message>",
                Some(("lead", "hi")),
            ),
            (
                "<cross-session-message>hi</cross-session-message>",
                Some(("another session", "hi")),
            ),
            (
                "<cross-session-message from=\"x\"></cross-session-message>",
                None,
            ),
            ("<cross-session-messages are odd", None),
            ("why does <cross-session-message> show?", None),
            ("<system-reminder>Today</system-reminder>", None),
        ];
        for (text, want) in cases {
            let want = want.map(|(f, t)| (f.to_owned(), t.to_owned()));
            assert_eq!(peer(text), want, "{text}");
        }
    }

    #[test]
    fn only_a_user_line_is_a_peer() {
        let text = "<cross-session-message from=\"x\">hi</cross-session-message>";
        assert_eq!(message(Role::Assistant, text), None);
        assert_eq!(
            said(Role::Assistant, "hi"),
            Some(Message::said(Role::Assistant, "hi"))
        );
        assert_eq!(
            said(Role::User, "<command-name>/clear</command-name>"),
            None
        );
        assert_eq!(said(Role::User, ""), None);
    }
}
