//! A column's re-read of its pane (`capture-pane` of the scrollback and the screen, then the info line), turned into the snapshot that replaces the screen, with the output held meanwhile.

use super::lines::{HISTORY, INFO};
use super::{Out, Pending, Reply, Session, Snapshot};

/// tmux's `#{cursor_shape}` as DECSCUSR's number (0: nothing asked, the user's beam). Where
/// it can't tell, the beam too, or the block of a full-screen program.
fn cursor_style(shape: &str, alternate: bool) -> u8 {
    match shape {
        "block" => 2,
        "underline" => 4,
        "bar" => 6,
        "?" if alternate => 2,
        _ => 0,
    }
}

impl Session {
    /// Captures the client's current pane; with `history`, its scrollback as well.
    pub(super) fn reread(&mut self, history: bool, out: &mut Vec<Out>) {
        let t = self
            .mirror
            .as_ref()
            .map_or(String::new(), |m| format!(" -t {}", m.pane));
        if history {
            let line = format!("capture-pane{t} -p -e -J -S -{HISTORY} -E -1");
            self.send(line, Pending::History, out);
        }
        self.send(format!("capture-pane{t} -p -e"), Pending::Screen, out);
        let line = format!("display-message{t} -p '{INFO}'");
        self.send(line, Pending::Info { history }, out);
    }

    /// The info line completes a re-read: the snapshot, then the output held since.
    pub(super) fn info(&mut self, r: &Reply, with_history: bool, out: &mut Vec<Out>) {
        let history = self.history.take();
        let screen = self.screen.take();
        let held = self.held.take().unwrap_or_default();
        let text = String::from_utf8_lossy(&r.body.join(&b'\n')).into_owned();
        let mut words = text.split_whitespace();
        let pane = words.next().and_then(|w| w.strip_prefix('%')?.parse().ok());
        let mut num = || words.next().and_then(|w| w.parse::<u32>().ok());
        let (cols, rows, hsize, x, y) = (num(), num(), num(), num(), num());
        let (alternate, visible) = (num(), num());
        let shape = words.next().unwrap_or_default();
        let modes = words.next().unwrap_or_default().split('+');
        let modes = modes.filter_map(|m| m.parse().ok()).collect();
        if self.own.is_none() && self.mirror.is_none() {
            self.own = words
                .next()
                .zip(words.next())
                .map(|(w, s)| (w.into(), s.into()));
        }
        let (Some(pane), Some(screen), true) = (pane, screen, r.ok) else {
            return;
        };
        let clamp = |v: Option<u32>| u16::try_from(v.unwrap_or(0)).unwrap_or(u16::MAX);
        self.pane = Some(pane);
        let shown = screen.clone();
        out.push(Out::Reload(Snapshot {
            cols: clamp(cols).max(1),
            rows: clamp(rows).max(1),
            // With no scrollback, `-S -n -E -1` clamps to the screen's first line.
            history: with_history.then(|| {
                let any = hsize.unwrap_or(0) > 0;
                history.filter(|_| any).unwrap_or_default()
            }),
            screen,
            cursor: (clamp(x), clamp(y)),
            alternate: alternate == Some(1),
            cursor_visible: visible != Some(0),
            cursor_style: cursor_style(shape, alternate == Some(1)),
            modes,
        }));
        self.saw(&shown, out);
        for (_, data) in held.into_iter().filter(|(p, _)| *p == pane) {
            self.saw(&data, out);
            out.push(Out::Feed(data));
        }
        // A mirror's program is already reading: keys typed before the pane was known go now.
        if self.settled {
            out.extend(self.settled());
        }
    }

    /// Output of the shown pane: the first that isn't blank asks for `settled`.
    pub(super) fn saw(&mut self, data: &[u8], out: &mut Vec<Out>) {
        if !self.printed && data.iter().any(|b| !b.is_ascii_whitespace()) {
            self.printed = true;
            out.push(Out::Printed);
        }
    }
}
