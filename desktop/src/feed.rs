//! Feeding a channel into a view: each item goes to the view on its thread until the channel
//! ends or the view is gone. Server streams come in through `client::stream`.

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{Context, Task};

/// Hands each item of `rx` to the view through `on`; the task ends with the channel or the view.
pub fn feed<V: 'static, T: 'static>(
    mut rx: UnboundedReceiver<T>,
    cx: &mut Context<V>,
    on: impl Fn(&mut V, T, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(item) = rx.next().await {
            if this.update(cx, |v, cx| on(v, item, cx)).is_err() {
                return;
            }
        }
    })
}
