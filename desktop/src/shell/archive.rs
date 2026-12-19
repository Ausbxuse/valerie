//! An archive search hit's Enter: the past session read-only in a column beside, at the message.

use gpui::{Context, Window, prelude::*};
use valerie_proto::past::Past;

use super::view::Shell;
use crate::archive::view::PastView;
use crate::files::view::Closed;

/// The reading column's width, as a share of the window.
const SHARE: f32 = 0.5;

impl Shell {
    pub(super) fn read_past(&mut self, past: Past, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.new(|cx| PastView::new(past, window, cx));
        let closed = cx.subscribe_in(&view, window, |this, v, _: &Closed, window, cx| {
            this.close_view(v.entity_id(), window, cx);
        });
        self.open(Box::new(view), SHARE, vec![closed], window, cx);
    }
}
