//! Per-browser state shared with CEF's callbacks, and painting a CEF paint into it.

use super::*;

#[derive(Default)]
pub(crate) struct View {
    /// logical px
    pub(crate) w: u32,
    pub(crate) h: u32,
    pub(crate) scale: f32,
    pub(crate) page: Vec<u8>,
    pub(crate) pw: u32,
    pub(crate) ph: u32,
    /// A `<select>` dropdown and the like: drawn by CEF as a separate popup
    /// element, composited over the page here.
    pub(crate) popup: Option<Rect>,
    pub(crate) popup_px: Vec<u8>,
    pub(crate) popw: u32,
    pub(crate) poph: u32,
}

impl View {
    pub(crate) fn compose(&self) -> Vec<u8> {
        let mut out = self.page.clone();
        let Some(r) = &self.popup else { return out };
        if self.popup_px.is_empty() {
            return out;
        }
        // popup rect is in logical px; its pixels are device px
        let s = if self.scale > 0.0 { self.scale } else { 1.0 };
        let (x0, y0) = ((r.x as f32 * s).round() as i64, (r.y as f32 * s).round() as i64);
        for row in 0..self.poph as i64 {
            let y = y0 + row;
            if y < 0 || y >= self.ph as i64 {
                continue;
            }
            let (sx0, dx0) = if x0 < 0 { (-x0, 0) } else { (0, x0) };
            let n = (self.popw as i64 - sx0).min(self.pw as i64 - dx0);
            if n <= 0 {
                continue;
            }
            let src = ((row * self.popw as i64 + sx0) * 4) as usize;
            let dst = ((y * self.pw as i64 + dx0) * 4) as usize;
            let len = (n * 4) as usize;
            out[dst..dst + len].copy_from_slice(&self.popup_px[src..src + len]);
        }
        out
    }
}

pub(crate) type Shared = Arc<Mutex<View>>;

thread_local! {
    pub(crate) static BROWSERS: RefCell<HashMap<Id, (Browser, Shared)>> = RefCell::new(HashMap::new());
}

#[derive(Clone)]
pub(crate) struct H {
    pub(crate) id: Id,
    pub(crate) view: Shared,
}


/// One painted element (CPU buffer, or a dmabuf's pixels copied out): `src` is
/// `width * height * 4` BGRA.
pub(crate) fn paint_view(hd: &H, type_: PaintElementType, dirty_rects: Option<&[Rect]>, src: &[u8], w: u32, h: u32) {
    let n = w as usize * h as usize * 4;
    let (width, height) = (w as i32, h as i32);
            let mut v = hd.view.lock().unwrap();
            if type_ != PaintElementType::VIEW {
                v.popup_px.clear();
                v.popup_px.extend_from_slice(src);
                v.popw = width as u32;
                v.poph = height as u32;
                if !v.page.is_empty() {
                    let px = v.compose();
                    emit_frame(hd.id, v.pw, v.ph, px);
                }
                return;
            }
            let full = [0, 0, w, h];
            let same_size = v.pw == w && v.ph == h && v.page.len() == n;
            // what CEF says changed: its dirty rectangles' bounding box, clamped
            let bbox = match dirty_rects {
                Some(rs) if same_size && !rs.is_empty() => {
                    let (mut x0, mut y0, mut x1, mut y1) = (i64::MAX, i64::MAX, 0i64, 0i64);
                    for r in rs {
                        x0 = x0.min(r.x as i64);
                        y0 = y0.min(r.y as i64);
                        x1 = x1.max(r.x as i64 + r.width as i64);
                        y1 = y1.max(r.y as i64 + r.height as i64);
                    }
                    let (x0, y0) = (x0.clamp(0, w as i64), y0.clamp(0, h as i64));
                    let (x1, y1) = (x1.clamp(x0, w as i64), y1.clamp(y0, h as i64));
                    [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32]
                }
                _ => full,
            };
            let [bx, by, bw, bh] = bbox;
            if bw == 0 || bh == 0 {
                return;
            }
            let is_full = bbox == full;
            if is_full {
                v.page.clear();
                v.page.extend_from_slice(src);
                v.pw = w;
                v.ph = h;
            } else {
                // CEF repaints on invalidations that change nothing (a caret timer,
                // an animation that ended under something opaque): rows that are the
                // same are not sent, so valerie does not redraw
                let mut changed = false;
                for row in by..by + bh {
                    let o = (row as usize * w as usize + bx as usize) * 4;
                    let l = bw as usize * 4;
                    if v.page[o..o + l] != src[o..o + l] {
                        changed = true;
                        v.page[o..o + l].copy_from_slice(&src[o..o + l]);
                    }
                }
                if !changed {
                    return;
                }
            }
            if v.popup.is_some() {
                let px = v.compose();
                emit_frame(hd.id, v.pw, v.ph, px);
            } else {
                drop(v);
                emit_rect(hd.id, &hd.view, bbox, full);
            }
            if std::env::var_os("VALERIE_BROWSER_TRACE").is_some() {
                eprintln!("paint {:?} {}x{} dirty {:?}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 100000, w, h, dirty_rects.map(|d| d.len()));
            }
}
