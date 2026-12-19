//! The window's root view: each frame's own bookkeeping (`still::frame`, `calm::frame`, a key
//! glide's scroll, the open agent seen), then the shell, kept (`still::view`) on a frame the shell
//! heard of no change for. gpui draws the root every frame; a kept shell that a view inside it was
//! notified in (a working agent's mark, a terminal's line) is replayed around that view, which
//! alone is drawn again.

use gpui::{Context, Entity, IntoElement, Render, StyleRefinement, Styled, Window};

use super::view::Shell;
use crate::still;

pub struct Root {
    shell: Entity<Shell>,
    settling: bool,
}

impl Root {
    pub fn new(shell: Entity<Shell>) -> Root {
        Root {
            shell,
            settling: false,
        }
    }

    /// One timer per gesture. New input extends its deadline without
    /// scheduling another timer or drawing identical frames between deltas.
    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.settling || still::remaining().is_none() {
            return;
        }
        self.settling = true;
        cx.spawn(async move |this, cx| {
            while let Some(wait) = still::remaining() {
                if wait.is_zero() {
                    break;
                }
                cx.background_executor().timer(wait).await;
            }
            let _ = this.update(cx, |this, cx| {
                this.settling = false;
                if still::remaining().is_some() {
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let s = self.shell.read(cx);
        let last = s.frame_at;
        let picking = matches!(s.overlay, Some(super::overlay::Overlay::Picker { .. }));
        // A composited destination already has its final hit areas. Preserve
        // the cached sheets on landing too, unless their content changed.
        let gliding = s.glide.moving() || s.snapshots.active();
        if last.is_some() && !gliding {
            // A live switch translated the hit areas and needs to refresh them.
            still::changed();
        }
        let (agents, status) = (s.agents.clone(), s.status.clone());
        if agents.read(cx).gliding() {
            still::scrolled(s.agent_column.entity_id(), "shell:gliding");
        }
        if still::frame(gliding) {
            // Restore text hit areas and let the normal column observer
            // decide whether anything outside the thread changed.
            let thread = agents.clone();
            cx.defer_in(window, move |_, _, cx| {
                thread.update(cx, |_, cx| cx.notify())
            });
        }
        self.settle(cx);
        crate::calm::frame(window);
        let open = agents.read(cx).state().open.clone();
        status.update(cx, |s, _| s.visit(open.as_ref()));
        if last.is_some() || picking {
            // Keep the columns cached, but lay out the picker on each frame. A replay of
            // the whole shell can otherwise show an earlier query after a burst of keys.
            self.shell.clone().into()
        } else {
            still::view(self.shell.clone(), StyleRefinement::default().size_full())
        }
    }
}
