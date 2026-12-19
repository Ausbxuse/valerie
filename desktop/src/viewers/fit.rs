//! Fitting pictures into a view: an image fitted (never past one image pixel per logical pixel),
//! zoomed about its centre and panned within its overflow; a video enlarged to its stage and
//! decoded at the shown size.

use super::keys::Cmd;

/// The scale that fits `w × h` into the view, at most 1.
pub fn fit_scale(w: f32, h: f32, view_w: f32, view_h: f32) -> f32 {
    let s = (view_w / w.max(1.0)).min(view_h / h.max(1.0));
    s.clamp(1e-3, 1.0)
}

/// The shown size at `zoom` (1 = fitted).
pub fn shown(size: (u32, u32), (vw, vh): (f32, f32), zoom: f32) -> (f32, f32) {
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let s = fit_scale(w, h, vw, vh) * zoom;
    (w * s, h * s)
}

/// The pan range on one axis; a picture smaller than the view stays centred.
fn pan_limit(shown: f32, view: f32) -> f32 {
    ((shown - view) / 2.0).max(0.0)
}

/// An image's zoom (1 = fitted) and pan (logical px from centred).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageZoom {
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
}

impl Default for ImageZoom {
    fn default() -> Self {
        ImageZoom {
            zoom: 1.0,
            x: 0.0,
            y: 0.0,
        }
    }
}

impl ImageZoom {
    /// Applies a zoom or pan command for a picture of `size` image px in `view`; false for a
    /// command that is not this machine's.
    pub fn apply(&mut self, cmd: &Cmd, size: (u32, u32), view: (f32, f32)) -> bool {
        match *cmd {
            Cmd::Pan(dx, dy) => {
                let (x, y) = (self.x + dx * view.0 * 0.12, self.y + dy * view.1 * 0.12);
                self.place(self.zoom, x, y, size, view);
            }
            Cmd::Zoom(factor) => self.zoom_by(factor, size, view),
            Cmd::ZoomFit => *self = ImageZoom::default(),
            _ => return false,
        }
        true
    }

    /// The wheel: each notch zooms by 1.1, up zooming in.
    pub fn wheel(&mut self, dy: f32, size: (u32, u32), view: (f32, f32)) {
        if dy != 0.0 {
            self.zoom_by(if dy > 0.0 { 1.1 } else { 1.0 / 1.1 }, size, view);
        }
    }

    /// Where the picture sits: left, top, width, height in logical px.
    pub fn frame(&self, size: (u32, u32), view: (f32, f32)) -> [f32; 4] {
        let (w, h) = shown(size, view, self.zoom);
        let left = (view.0 - w) / 2.0 - self.x;
        [left, (view.1 - h) / 2.0 - self.y, w, h]
    }

    /// Zooms up to 16 image px per logical px and down to a quarter of the fit, keeping the
    /// point at the centre where it was.
    fn zoom_by(&mut self, factor: f32, size: (u32, u32), view: (f32, f32)) {
        let fit = fit_scale(size.0 as f32, size.1 as f32, view.0, view.1);
        let z = (self.zoom * factor).clamp(0.25, (16.0 / fit).max(1.0));
        let k = z / self.zoom;
        self.place(z, self.x * k, self.y * k, size, view);
    }

    fn place(&mut self, zoom: f32, x: f32, y: f32, size: (u32, u32), view: (f32, f32)) {
        let (sw, sh) = shown(size, view, zoom);
        let (lx, ly) = (pan_limit(sw, view.0), pan_limit(sh, view.1));
        *self = ImageZoom {
            zoom,
            x: x.clamp(-lx, lx),
            y: y.clamp(-ly, ly),
        };
    }
}

/// A video fitted into its stage, enlarged if small (as players do), in logical px.
pub fn video_fit(size: (u32, u32), (vw, vh): (f32, f32)) -> (f32, f32) {
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let s = (vw / w).min(vh / h).max(1e-3);
    (w * s, h * s)
}

/// The size ffmpeg decodes frames at: the shown size in device px, even sides (yuv420 scalers
/// want them), so the GPU never stretches a frame.
pub fn decode_size(size: (u32, u32), view: (f32, f32), scale: f32) -> (u32, u32) {
    let (w, h) = video_fit(size, view);
    let even = |v: f32| ((v * scale).round() as u32 & !1).max(2);
    (even(w), even(h))
}

#[cfg(test)]
mod tests {
    use super::{ImageZoom, decode_size, fit_scale, video_fit};
    use crate::viewers::keys::Cmd;

    const VIEW: (f32, f32) = (1000.0, 800.0);
    const PHOTO: (u32, u32) = (4000, 3000);

    #[test]
    fn fitting() {
        let check = [
            ((4000.0, 3000.0, 800.0, 600.0), 0.2),
            ((400.0, 300.0, 800.0, 600.0), 1.0),
            ((1000.0, 100.0, 500.0, 600.0), 0.5),
            ((0.0, 0.0, 0.0, 0.0), 1e-3),
        ];
        for ((w, h, vw, vh), want) in check {
            let got = fit_scale(w, h, vw, vh);
            assert!((got - want).abs() < 1e-6, "{w}x{h} in {vw}x{vh}: {got}");
        }
    }

    #[test]
    fn keys_zoom_and_pan_within_the_overflow() {
        // (commands, zoom, x, y)
        let check = |cmds: &[Cmd], want: (f32, f32, f32)| {
            let mut z = ImageZoom::default();
            for c in cmds {
                assert!(z.apply(c, PHOTO, VIEW), "{c:?}");
            }
            assert_eq!((z.zoom, z.x, z.y), want, "{cmds:?}");
        };
        check(&[Cmd::Pan(1.0, 0.0)], (1.0, 0.0, 0.0));
        check(&[Cmd::Zoom(2.0), Cmd::Pan(1.0, 1.0)], (2.0, 120.0, 96.0));
        check(&[Cmd::Zoom(2.0), Cmd::Pan(9.0, 0.0)], (2.0, 500.0, 0.0));
        check(
            &[Cmd::Zoom(2.0), Cmd::Pan(1.0, 0.0), Cmd::Zoom(0.5)],
            (1.0, 0.0, 0.0),
        );
        check(&[Cmd::Zoom(0.01)], (0.25, 0.0, 0.0));
        check(&[Cmd::Zoom(1000.0)], (64.0, 0.0, 0.0));
        check(
            &[Cmd::Zoom(3.0), Cmd::Pan(1.0, 1.0), Cmd::ZoomFit],
            (1.0, 0.0, 0.0),
        );
        let mut small = ImageZoom::default();
        small.apply(&Cmd::Zoom(1000.0), (100, 100), VIEW);
        assert_eq!(small.zoom, 16.0, "16 view px per image px at most");
    }

    #[test]
    fn the_wheel_and_the_frame() {
        let mut z = ImageZoom::default();
        assert!(!z.apply(&Cmd::Rotate, PHOTO, VIEW));
        assert_eq!(z.frame(PHOTO, VIEW), [0.0, 25.0, 1000.0, 750.0]);
        assert_eq!(z.frame((200, 100), VIEW), [400.0, 350.0, 200.0, 100.0]);
        z.wheel(1.0, PHOTO, VIEW);
        assert!((z.zoom - 1.1).abs() < 1e-6);
        assert!((z.frame(PHOTO, VIEW)[2] - 1100.0).abs() < 1e-3);
    }

    #[test]
    fn videos_fill_their_stage_at_device_pixels() {
        assert_eq!(video_fit((640, 360), VIEW), (1000.0, 562.5));
        assert_eq!(video_fit((360, 640), VIEW), (450.0, 800.0));
        assert_eq!(decode_size((640, 360), VIEW, 2.0), (2000, 1124));
        assert_eq!(decode_size((641, 361), (100.0, 100.0), 1.0), (100, 56));
    }
}
