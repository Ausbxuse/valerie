//! The running CEF host: commands written by a thread of their own (a wedged host never
//! blocks the UI), events read by another that turns each BGRA frame into an image off the
//! UI thread, and a third that reaps the process. Dropping it quits the host.

use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::path::Path;
use std::process::ChildStdout;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use browser_wire::{Cmd, Event, Id, read_event, write_cmd};
use gpui::RenderImage;

/// What the reader thread hands the column.
pub enum Msg {
    Event(Event),
    /// A whole frame of page `id`, `w`×`h` device px.
    Frame {
        id: Id,
        image: Arc<RenderImage>,
    },
    /// The host is gone, and why.
    Exited(String),
}

/// How long a host told to quit has before it is killed by its pid.
const QUIT_GRACE: Duration = Duration::from_secs(3);

pub struct Host {
    tx: mpsc::Sender<Cmd>,
    pid: u32,
}

impl Host {
    /// Starts `bin`; its events arrive on the returned channel until it exits.
    pub fn spawn(bin: &Path, dark: bool) -> std::io::Result<(Host, async_channel::Receiver<Msg>)> {
        let mut child = super::launch::command(bin, dark).spawn()?;
        let pid = child.id();
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(std::io::Error::other("the host has no pipes"));
        };
        let (tx, commands) = mpsc::channel::<Cmd>();
        thread("browser-cmd", move || {
            while let Ok(cmd) = commands.recv() {
                let quit = cmd == Cmd::Quit;
                if write_cmd(&mut stdin, &cmd)
                    .and_then(|()| stdin.flush())
                    .is_err()
                    || quit
                {
                    break;
                }
            }
        })?;
        // Reaped on its own thread: CEF's helpers inherit stdout and keep it open after the
        // host exits, so a wait behind the read would leave a zombie.
        let (status_tx, status) = mpsc::channel::<String>();
        thread("browser-reap", move || {
            let why = child
                .wait()
                .map_or_else(|e| e.to_string(), |s| s.to_string());
            let _ = status_tx.send(why);
        })?;
        let (events_tx, events) = async_channel::unbounded::<Msg>();
        thread("browser-events", move || {
            let why = read_events(stdout, &events_tx);
            let tail = status
                .recv_timeout(Duration::from_secs(5))
                .unwrap_or_default();
            let _ = events_tx.send_blocking(Msg::Exited(format!("{why} {tail}")));
        })?;
        Ok((Host { tx, pid }, events))
    }

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx.send(cmd);
    }

    /// A sender for code that runs outside the view (the page's paint).
    pub fn sender(&self) -> mpsc::Sender<Cmd> {
        self.tx.clone()
    }
}

impl Drop for Host {
    /// Quit politely (CEF flushes cookies); still there after `QUIT_GRACE`, killed by pid.
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Quit);
        let pid = self.pid;
        let _ = thread("browser-quit", move || {
            std::thread::sleep(QUIT_GRACE);
            if Path::new(&format!("/proc/{pid}")).exists() {
                // SAFETY: a plain signal to our own child's pid.
                unsafe { libc::kill(pid as i32, libc::SIGKILL) };
            }
        });
    }
}

fn thread(name: &str, run: impl FnOnce() + Send + 'static) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(run)
        .map(drop)
}

/// Reads the host's stdout until it closes or the column is gone; returns why it stopped.
fn read_events(stdout: ChildStdout, tx: &async_channel::Sender<Msg>) -> String {
    let mut r = BufReader::with_capacity(1 << 20, stdout);
    let mut last: HashMap<Id, Vec<u8>> = HashMap::new();
    loop {
        let msg = match read_event(&mut r) {
            Ok(None) => return "it exited".into(),
            Err(e) => return format!("its pipe failed: {e}"),
            Ok(Some((Event::Frame { id, w, h, rect }, px))) => {
                let Some(bytes) = whole_frame(last.remove(&id), (w, h), rect, px) else {
                    continue;
                };
                last.insert(id, bytes.clone());
                let Some(buffer) = image::RgbaImage::from_raw(w, h, bytes) else {
                    continue;
                };
                let image = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
                Msg::Frame { id, image }
            }
            Ok(Some((event, _))) => Msg::Event(event),
        };
        if tx.send_blocking(msg).is_err() {
            return String::new();
        }
    }
}

/// A frame's whole BGRA image: a full frame is its pixels as they came; a `rect` frame is the
/// previous image (same size) with those rows written over it. None when a rectangle has no
/// previous image of that size (the host sends a whole one soon).
pub fn whole_frame(
    prev: Option<Vec<u8>>,
    (w, h): (u32, u32),
    rect: Option<[u32; 4]>,
    px: Vec<u8>,
) -> Option<Vec<u8>> {
    let Some([x, y, rw, rh]) = rect else {
        return (px.len() == w as usize * h as usize * 4).then_some(px);
    };
    let mut out = prev.filter(|p| p.len() == w as usize * h as usize * 4)?;
    if x + rw > w || y + rh > h {
        return None;
    }
    let row = rw as usize * 4;
    for r in 0..rh as usize {
        let at = ((y as usize + r) * w as usize + x as usize) * 4;
        out[at..at + row].copy_from_slice(px.get(r * row..(r + 1) * row)?);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::whole_frame;

    #[test]
    fn a_rect_frame_writes_over_the_last_whole_one() {
        let whole = whole_frame(None, (2, 2), None, vec![0; 16]).unwrap();
        let got = whole_frame(Some(whole), (2, 2), Some([1, 1, 1, 1]), vec![9; 4]).unwrap();
        assert_eq!(&got[12..], &[9, 9, 9, 9]);
        assert_eq!(&got[..12], &[0; 12]);
        assert_eq!(
            whole_frame(None, (2, 2), Some([0, 0, 1, 1]), vec![9; 4]),
            None
        );
        assert_eq!(whole_frame(None, (2, 2), None, vec![0; 3]), None);
        let small = Some(vec![0; 16]);
        assert_eq!(
            whole_frame(small, (2, 2), Some([1, 1, 2, 1]), vec![9; 8]),
            None
        );
    }
}
