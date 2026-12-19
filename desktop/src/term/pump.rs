//! tmux's lines into a terminal view: the reader task (a burst at a time) and the moment a new shell starts reading keys.

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{Context, Task};

use super::view::TermView;

/// A shell reads keys a moment after its first output (its prompt may query the terminal first).
const SETTLE: std::time::Duration = std::time::Duration::from_millis(300);

pub(super) fn settle_soon(cx: &mut Context<TermView>) {
    cx.spawn(async move |this, cx| {
        cx.background_executor().timer(SETTLE).await;
        let _ = this.update(cx, |v, cx| {
            let outs = v.session.settled();
            v.apply(outs, cx);
        });
    })
    .detach();
}

/// Follows tmux's lines until it closes, a burst at a time.
pub(super) fn read(mut rx: UnboundedReceiver<Vec<u8>>, cx: &mut Context<TermView>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(first) = rx.next().await {
            let mut lines = vec![first];
            while let Ok(line) = rx.try_recv() {
                lines.push(line);
            }
            let alive = this.update(cx, |v, cx| {
                let outs = lines.iter().flat_map(|l| v.session.line(l)).collect();
                v.apply(outs, cx);
            });
            if alive.is_err() {
                return;
            }
        }
        let _ = this.update(cx, |v, cx| {
            let outs = v.session.eof();
            v.apply(outs, cx);
        });
    })
}
