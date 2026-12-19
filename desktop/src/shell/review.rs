//! The review column beside the agent (`R` in its thread): Enter opens the file in the editor
//! column at the hunk's line, q/Esc closes it.

use gpui::{Context, Entity, Window, prelude::*};

use super::view::Shell;
use crate::agents::view::AgentsView;
use crate::files::view::Closed;
use crate::review::view::{OpenAt, Requested, ReviewView};

/// The review column's width, as a share of the window.
const SHARE: f32 = 0.5;

impl Shell {
    pub(super) fn open_review(
        &mut self,
        _: &Entity<AgentsView>,
        Requested(files, agent): &Requested,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if files.is_empty() {
            return;
        }
        let (files, agent) = (files.clone(), agent.clone());
        let view = cx.new(|cx| ReviewView::new(files, agent, cx));
        let open = cx.subscribe_in(&view, window, |this, _, OpenAt(path, line), window, cx| {
            this.open_path_at(path.clone(), Some(*line), window, cx);
        });
        let closed = cx.subscribe_in(&view, window, |this, v, _: &Closed, window, cx| {
            this.close_view(v.entity_id(), window, cx);
        });
        self.open(Box::new(view), SHARE, vec![open, closed], window, cx);
    }
}
