//! Output to valerie: events in order, frames latest-wins per browser, written by one thread.

use super::*;

#[derive(Default)]
pub(crate) struct OutQ {
    pub(crate) events: VecDeque<Event>,
    pub(crate) frames: BTreeMap<Id, Pending>,
}

/// A frame waiting for the writer thread. Only the newest per browser is kept.
pub(crate) enum Pending {
    /// Whole pixels already composed (a popup is showing).
    Pixels(u32, u32, Vec<u8>),
    /// The page's own pixels in this rectangle (`[x, y, w, h]`), copied out by the
    /// writer at the moment it writes: a frame that never got written costs nothing,
    /// and two merge into their union.
    Rect(Shared, [u32; 4]),
}

pub(crate) fn union(a: [u32; 4], b: [u32; 4]) -> [u32; 4] {
    let (x0, y0) = (a[0].min(b[0]), a[1].min(b[1]));
    let (x1, y1) = ((a[0] + a[2]).max(b[0] + b[2]), (a[1] + a[3]).max(b[1] + b[3]));
    [x0, y0, x1 - x0, y1 - y0]
}

pub(crate) struct Out {
    pub(crate) q: Mutex<OutQ>,
    pub(crate) cv: Condvar,
}

pub(crate) fn out() -> &'static Out {
    pub(crate) static OUT: OnceLock<Out> = OnceLock::new();
    OUT.get_or_init(|| Out { q: Mutex::new(OutQ::default()), cv: Condvar::new() })
}

pub(crate) fn emit(e: Event) {
    let o = out();
    o.q.lock().unwrap().events.push_back(e);
    o.cv.notify_one();
}

pub(crate) fn emit_frame(id: Id, w: u32, h: u32, px: Vec<u8>) {
    let o = out();
    o.q.lock().unwrap().frames.insert(id, Pending::Pixels(w, h, px));
    o.cv.notify_one();
}

/// The page changed in `rect`; `full` is the whole page (a frame that replaces an
/// unwritten one of another kind must then cover the whole page too).
pub(crate) fn emit_rect(id: Id, view: &Shared, rect: [u32; 4], full: [u32; 4]) {
    let o = out();
    let mut q = o.q.lock().unwrap();
    let merged = match q.frames.get(&id) {
        Some(Pending::Rect(_, old)) => union(*old, rect),
        Some(Pending::Pixels(..)) => full,
        None => rect,
    };
    q.frames.insert(id, Pending::Rect(view.clone(), merged));
    drop(q);
    o.cv.notify_one();
}

pub(crate) fn writer() {
    let mut w = BufWriter::with_capacity(1 << 20, io::stdout().lock());
    let mut buf: Vec<u8> = Vec::new();
    loop {
        let (events, frames) = {
            let o = out();
            let mut q = o.q.lock().unwrap();
            while q.events.is_empty() && q.frames.is_empty() {
                q = o.cv.wait(q).unwrap();
            }
            (std::mem::take(&mut q.events), std::mem::take(&mut q.frames))
        };
        for e in events {
            if wire::write_event(&mut w, &e, None).is_err() {
                std::process::exit(0);
            }
        }
        for (id, f) in frames {
            let r = match f {
                Pending::Pixels(fw, fh, px) => {
                    wire::write_event(&mut w, &Event::Frame { id, w: fw, h: fh, rect: None }, Some(&px))
                }
                Pending::Rect(view, rect) => {
                    let v = view.lock().unwrap();
                    let (fw, fh) = (v.pw, v.ph);
                    let [x, y, rw, rh] = rect;
                    let x1 = (x + rw).min(fw);
                    let y1 = (y + rh).min(fh);
                    if v.page.len() != fw as usize * fh as usize * 4 || x >= x1 || y >= y1 {
                        continue;
                    }
                    let full = x == 0 && y == 0 && x1 == fw && y1 == fh;
                    let rect = [x, y, x1 - x, y1 - y];
                    buf.clear();
                    if full {
                        buf.extend_from_slice(&v.page);
                    } else {
                        for row in y..y1 {
                            let o = (row as usize * fw as usize + x as usize) * 4;
                            buf.extend_from_slice(&v.page[o..o + (x1 - x) as usize * 4]);
                        }
                    }
                    drop(v);
                    wire::write_event(&mut w, &Event::Frame { id, w: fw, h: fh, rect: (!full).then_some(rect) }, Some(&buf))
                }
            };
            if r.is_err() {
                std::process::exit(0);
            }
        }
    }
}
