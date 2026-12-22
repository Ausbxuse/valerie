//! What the host reports, kept in the tab it is about: frames, address, title, icon, loading,
//! find's count, script replies, and new tabs a page asks for (Ctrl-click: the system's browser).

use std::time::Duration;

use browser_wire::{Cmd, Event, Id, unhex};
use gpui::{ClipboardItem, Context, Image, ImageFormat};

use super::host::Msg;
use super::page::Page;
use super::places::{Places, now_secs};
use super::view::BrowserView;

/// How long a new address, title, icon or loading state waits for the page's own frame.
const WITH_FRAME: Duration = Duration::from_millis(100);

/// The page reports these just before it paints what a key did (a list that keeps its place in
/// the address does so on every `j`). Drawn at once, they put a frame or two in front of that one.
fn can_wait(m: &Msg) -> bool {
    use Event as E;
    matches!(
        m,
        Msg::Event(E::Url { .. } | E::Title { .. } | E::Loading { .. } | E::Favicon { .. })
    )
}

impl BrowserView {
    /// A new page in the host for `url`, its events routed into it (opened at the next paint
    /// while active, or by `tabs` in the background).
    pub(super) fn attach(&mut self, url: String, cx: &mut Context<Self>) -> Page {
        let mut page = Page::new(url);
        let Some(host) = &self.host else {
            return page;
        };
        let (id, events) = host.page();
        page.id = id;
        page.events = Some(cx.spawn(async move |this, cx| {
            while let Ok(msg) = events.recv().await {
                let gone = this.update(cx, |v, cx| v.on_msg(id, msg, &events, cx));
                if gone.is_err() {
                    break;
                }
            }
        }));
        page
    }

    /// The active tab changed: the input method types into it.
    pub(super) fn activated(&mut self) {
        (self.ime.tx, self.ime.page) = (self.host.as_ref().map(|h| h.sender()), self.tab.id);
    }

    fn page_mut(&mut self, id: Id) -> Option<&mut Page> {
        if self.tab.id == id {
            return Some(&mut self.tab);
        }
        self.ring.parked_mut().iter_mut().find(|p| p.id == id)
    }

    /// One message, then whatever else already waits: only the newest frame is kept.
    fn on_msg(
        &mut self,
        id: Id,
        msg: Msg,
        more: &async_channel::Receiver<Msg>,
        cx: &mut Context<Self>,
    ) {
        let mut msg = Some(msg);
        let mut wait = true;
        while let Some(m) = msg.take().or_else(|| more.try_recv().ok()) {
            wait &= can_wait(&m);
            match m {
                Msg::Exited(why) => return self.stopped(why, cx),
                Msg::Frame { image, .. } => self.page_mut(id).map(|p| p.frame = Some(image)),
                Msg::Event(e) => self.on_event(id, e, cx),
            };
        }
        if !wait {
            self.late = None;
            cx.notify();
        } else if self.late.is_none() {
            self.late = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(WITH_FRAME).await;
                let _ = this.update(cx, |v, cx| {
                    v.late = None;
                    cx.notify();
                });
            }));
        }
    }

    fn on_event(&mut self, id: Id, e: Event, cx: &mut Context<Self>) -> Option<()> {
        let visit = matches!(
            e,
            Event::Title { .. } | Event::Loading { loading: false, .. }
        );
        match e {
            Event::Loading { loading, .. } if id == self.tab.id => self.loading(loading),
            Event::Reply { tag, text, .. } if id == self.tab.id => self.on_reply(&tag, text, cx),
            Event::NewTab { url, .. } if std::mem::take(&mut self.ctrl_click) => cx.open_url(&url),
            Event::NewTab {
                url, foreground, ..
            } => self.open_tab(url, foreground, cx),
            e => {
                let p = self.page_mut(id)?;
                match e {
                    Event::Url { url, .. } => p.url = url,
                    Event::Title { title, .. } => p.title = title,
                    Event::Editable { on, .. } => p.editable = on,
                    Event::Loading { loading, .. } => p.loading = loading,
                    Event::Found { count, current, .. } => p.found = Some((current, count)),
                    Event::Favicon { png, .. } => {
                        let bytes = unhex(&png)?;
                        p.icon = Some(Image::from_bytes(ImageFormat::Png, bytes).into());
                    }
                    _ => {}
                }
            }
        }
        if visit && let Some(p) = self.page_mut(id) {
            let (url, title) = (p.url.clone(), p.title.clone());
            Places::get(cx).visit(&url, &title, now_secs());
        }
        Some(())
    }

    /// Every page went with the host: the parked tabs can come back with `X`.
    fn stopped(&mut self, why: String, cx: &mut Context<Self>) {
        let parked = self.ring.take_parked();
        self.closed.extend(parked.into_iter().map(|p| p.url));
        (self.host, self.tab.frame, self.tab.events) = (None, None, None);
        (self.tab.editable, self.hints) = (false, false);
        self.tab.sent.set(None);
        let body = format!("{why}\nr starts it again.");
        self.down = Some(("The browser stopped.".into(), body));
        cx.notify();
    }

    /// A new document has no text input focused and no hints; a loaded one gets the scrollbar.
    fn loading(&mut self, loading: bool) {
        if loading && !self.tab.loading {
            (self.tab.editable, self.hints) = (false, false);
        }
        if self.tab.loading && !loading {
            let (id, code) = (self.tab.id, super::scripts::SCROLLBAR_JS.into());
            self.send(Cmd::Js { id, code });
        }
        self.tab.loading = loading;
    }

    /// What a page script answered: the copied selection, the end of link hints (`F`: the link
    /// in a new tab).
    fn on_reply(&mut self, tag: &str, text: String, cx: &mut Context<Self>) {
        match tag {
            "copy" if !text.is_empty() => crate::clip::write(ClipboardItem::new_string(text), cx),
            "hints" if text.starts_with("open:") => {
                self.hints = false;
                self.open_tab(text[5..].to_string(), false, cx);
            }
            "hints" if text != "more" && !text.starts_with("shown") => self.hints = false,
            "hints" if text == "shown:0" => self.hints = false,
            // a key the page caught in a hidden box and has no use for
            "unused" if !self.hints => self.show_hints(text == "F"),
            "gi" if text == "focus" => self.tab.editable = true,
            "ga" => {
                let at = super::head::shown_url(&self.tab.url);
                let text = match text.trim() {
                    "" => format!("{}\n{}", self.tab.title, self.tab.url),
                    _ => text,
                };
                cx.emit(ToAgent { at, text });
            }
            "gp" => {
                let how = open_in_player(&text);
                self.note.say(format!("video: {how}"));
            }
            _ => {}
        }
    }
}

/// `ga`'s card for the window's agent, from the browser (the page's address and the selection,
/// else the page's title and address) or a PDF viewer (`file:page` and its text).
#[derive(Clone, Debug)]
pub struct ToAgent {
    pub at: String,
    pub text: String,
}

impl gpui::EventEmitter<ToAgent> for BrowserView {}

/// `gp`: the video in mpv when it is installed, else the desktop's default (`xdg-open`), as
/// iter-864's; what was started.
fn open_in_player(url: &str) -> String {
    use std::process::{Command, Stdio};
    for prog in ["mpv", "xdg-open"] {
        let mut cmd = Command::new(prog);
        // mpv ends with the app; xdg-open hands over to the desktop's player and ends itself
        crate::child::dies_with_app(&mut cmd)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null());
        if let Ok(mut child) = cmd.stderr(Stdio::null()).spawn() {
            std::thread::spawn(move || child.wait());
            return format!("opened in {prog}");
        }
    }
    "no player found (mpv, xdg-open)".into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_header_and_tabs_show_waits_for_a_frame() {
        let (id, url) = (1, String::new());
        assert!(can_wait(&Msg::Event(Event::Url { id, url })));
        assert!(!can_wait(&Msg::Event(Event::Editable { id, on: true })));
        assert!(!can_wait(&Msg::Exited(String::new())));
    }
}
