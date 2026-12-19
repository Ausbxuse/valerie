//! A note's backlinks in the right margin (iter-864's margins, "editorial"): the notes that link here, each as its quoted sentence (this note's name lit) signed with its name and age; a click opens that note at the link.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{AnyElement, Context, HighlightStyle, SharedString, StyledText, div, prelude::*, px};
use valerie_proto::routes;
use valerie_proto::vault::{Backlink, Backlinks};

use super::view::EditorView;
use crate::client;
use crate::fonts::SANS;
use crate::theme::Theme;

/// A backlink was clicked: open this note at this line (1-based).
#[derive(Clone, PartialEq, gpui::Action)]
#[action(namespace = valerie, no_json)]
pub struct OpenBacklink(pub PathBuf, pub usize);

/// The margin's width and its gap to the reading column, as the outline's.
const WIDTH: f32 = 196.0;
const GAP: f32 = 28.0;
const QUOTE: f32 = 12.5;
const CAPS: f32 = 10.0;
/// Quotes shown; the rest are counted.
const SHOWN: usize = 3;
/// An answer older than this is asked again when the note is next drawn.
const FRESH: Duration = Duration::from_secs(15);

struct Known {
    asked: Instant,
    found: Option<Arc<Backlinks>>,
}

thread_local! {
    /// The server's last answer for each note's path.
    static KNOWN: RefCell<HashMap<String, Known>> = RefCell::new(HashMap::new());
}

/// Asks the server (on `host`, else this window's) for the backlinks of the note at `path`
/// when its last answer is stale; the editor redraws when the answer comes.
pub fn follow(path: Option<&str>, host: Option<&str>, cx: &mut Context<EditorView>) {
    let Some(path) = path else { return };
    let key = path.to_owned();
    let stale = KNOWN.with_borrow_mut(|k| {
        let stale = k.get(&key).is_none_or(|n| n.asked.elapsed() > FRESH);
        if stale {
            let found = k.remove(&key).and_then(|n| n.found);
            let asked = Instant::now();
            k.insert(key.clone(), Known { asked, found });
        }
        stale
    });
    if !stale {
        return;
    }
    let route = routes::on(host.unwrap_or_default(), &routes::backlinks(&key));
    cx.spawn(async move |this, cx| {
        let got = cx
            .background_spawn(async move { client::get(&route) })
            .await;
        let Some(found) = got.ok().and_then(|b| serde_json::from_str(&b).ok()) else {
            return;
        };
        KNOWN.with_borrow_mut(|k| {
            if let Some(n) = k.get_mut(&key) {
                n.found = Some(Arc::new(found));
            }
        });
        let _ = this.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

/// The margin, for the gutter right of the reading column (it starts `GAP` after it), `room`
/// px wide; None when it doesn't fit or nothing links here.
pub fn margin(path: Option<&str>, room: f32, theme: &Theme) -> Option<AnyElement> {
    let path = path?;
    let found = KNOWN.with_borrow(|k| k.get(path).and_then(|n| n.found.clone()))?;
    if found.links.is_empty() || room < WIDTH + GAP {
        return None;
    }
    let base = vault_root(path, &found.note);
    let now = chrono::Utc::now().timestamp();
    let n = found.links.len();
    let head = caps(&format!("Mentioned in · {n}"), theme.text_3);
    let entries = found.links.iter().take(SHOWN).enumerate();
    let entries = entries.map(|(i, b)| entry(i, b, &base, now, theme));
    let more = (n > SHOWN).then(|| {
        let more = format!("and {} more", n - SHOWN);
        div()
            .mt(px(14.0))
            .italic()
            .text_color(theme.text_3)
            .child(more)
    });
    let el = div()
        .mt(px(48.0))
        .ml(px(GAP))
        .w(px(WIDTH))
        .flex_shrink_0()
        .font_family(SANS)
        .text_size(px(QUOTE))
        .child(head)
        .children(entries)
        .children(more);
    Some(el.into_any_element())
}

/// Where the vault is on this machine: the asked path less the note's own path in the vault.
fn vault_root(asked: &str, note: &str) -> PathBuf {
    let base = asked.strip_suffix(note).unwrap_or(asked);
    PathBuf::from(base)
}

fn caps(text: &str, colour: gpui::Hsla) -> gpui::Div {
    div()
        .text_size(px(CAPS))
        .text_color(colour)
        .child(text.to_uppercase())
}

/// One backlink: “its sentence”, then — NAME · AGE.
fn entry(i: usize, b: &Backlink, base: &Path, now: i64, theme: &Theme) -> impl IntoElement {
    let text = format!("“{}”", b.quote);
    let lit = (b.hl.0 + "“".len())..(b.hl.1 + "“".len());
    let lit = lit.end.le(&text.len()).then(|| {
        let style = HighlightStyle {
            color: Some(theme.text),
            ..Default::default()
        };
        (lit, style)
    });
    let quote = StyledText::new(SharedString::from(text)).with_highlights(lit);
    let age = super::facts::age(b.modified as i64, now);
    let sign = format!("— {} · {age}", b.name);
    let open = OpenBacklink(base.join(&b.path), b.line);
    div()
        .id(("backlink", i))
        .mt(px(18.0))
        .cursor_pointer()
        .child(
            div()
                .italic()
                .text_color(theme.text_2)
                .line_clamp(4)
                .child(quote),
        )
        .child(caps(&sign, theme.text_2).mt(px(5.0)).truncate())
        .on_click(move |_, window, cx| window.dispatch_action(Box::new(open.clone()), cx))
}

#[cfg(test)]
mod tests {
    use super::vault_root;
    use std::path::PathBuf;

    #[test]
    fn the_vault_is_where_the_note_sits() {
        let cases = [
            (
                "/home/z/Valkrie/notes/Seeds.md",
                "notes/Seeds.md",
                "/home/z/Valkrie/",
            ),
            ("/v/Garden.md", "Garden.md", "/v/"),
            ("/v/Garden.md", "", "/v/Garden.md"),
        ];
        for (asked, note, want) in cases {
            assert_eq!(vault_root(asked, note), PathBuf::from(want), "{asked}");
        }
    }
}
