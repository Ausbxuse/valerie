//! An editor column's nvim through its life: started (here or over ssh) and followed, put down when it ends with the down screen saying why, respawned with its files and cursor after a crash (respawn.rs), and restarted (Enter) or closed (q) from the down screen.

use std::ffi::OsString;
use std::time::Instant;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{Context, KeyDownEvent, Task};
use rmpv::Value;

use super::down::{Down, Ended};
use super::redraw::Screen;
use super::respawn::{After, restore};
use super::rpc::In;
use super::session::{Session, launch_args};
use super::view::{EditorView, Exited};

impl EditorView {
    /// Starts nvim on `launch` (`launch_args`) in the column's folder, on its host.
    pub(super) fn spawn(&mut self, launch: &[OsString], cx: &mut Context<Self>) {
        let (dark, line) = self.look;
        let host = self.host.as_deref();
        match Session::start(host, &self.cwd, launch, (80, 24), dark, false) {
            Ok((s, rx)) => {
                s.separator(line);
                self.session = Some(s);
                self.down = None;
                self.screen = Screen::default();
                self._reader = read(rx, cx);
            }
            Err(e) => {
                let title = format!("nvim didn't start: {e}");
                self.down = Some(Down::after_exit(&Ended::WentAway, "").retitled(title));
            }
        }
        cx.notify();
    }

    /// nvim's output closed: respawn it on what it had open, or show why it is down.
    pub(super) fn exited(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session.take() else { return };
        let (ended, stderr) = s.nvim.ended().unwrap_or((Ended::WentAway, String::new()));
        let down = Down::after_exit(&ended, &stderr);
        eprintln!("valerie: {}", down.lines().join(" / "));
        match self
            .supervisor
            .exited(ended == Ended::Exited, Instant::now())
        {
            After::Spawn => self.respawn(cx),
            After::Close => cx.emit(Exited),
            After::Down(why) => {
                self.down = Some(down.retitled(why));
                cx.notify();
            }
        }
    }

    /// A new nvim on the listed files, the shown one with its cursor.
    fn respawn(&mut self, cx: &mut Context<Self>) {
        let notes = std::mem::take(&mut self.notes);
        let (files, cmds) = restore(&notes.buffers, notes.current, (notes.line.0, self.col));
        let files = if files.is_empty() {
            self.first.clone()
        } else {
            files
        };
        self.spawn(&launch_args(&files, &cmds), cx);
    }

    /// The down screen's keys: Enter restarts (the count starts again), q closes the column.
    pub(super) fn down_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        match ev.keystroke.key.as_str() {
            "enter" => {
                self.supervisor.restart();
                self.respawn(cx);
            }
            "q" => cx.emit(Exited),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Keeps the cursor's column from `valerie_line` (line, count, column) for a respawn.
    pub(super) fn note_cursor(&mut self, method: &str, args: &[Value]) {
        if method == "valerie_line" {
            self.col = args.get(2).and_then(Value::as_u64).unwrap_or(0) as usize;
        }
    }
}

impl Down {
    fn retitled(mut self, title: String) -> Down {
        self.title = title;
        self
    }
}

/// Follows nvim's messages until it exits, a burst at a time.
pub(super) fn read(mut rx: UnboundedReceiver<In>, cx: &mut Context<EditorView>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(first) = rx.next().await {
            let mut batch = vec![first];
            while let Ok(more) = rx.try_recv() {
                batch.push(more);
            }
            if this
                .update(cx, |v, cx| {
                    let rest = v.asks(batch, cx);
                    v.take(rest, cx)
                })
                .is_err()
            {
                return;
            }
        }
    })
}
