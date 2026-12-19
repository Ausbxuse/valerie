//! Horizontal switches from the GPU's last frame and the live destination scene.
//! Only the leaving sheets use old pixels. A new key or an overlay returns to live
//! layout at the current spring positions, including the velocity of a reversal.

use std::sync::OnceLock;
use std::time::Instant;

use gpui::{Context, Hsla, SlideStrip, SurfaceSlide, Window, px};

use super::glide::{Glide, rest};
use super::root::Root;
use super::strip::{ColId, Placed};
use super::view::Shell;
use crate::glass;
use crate::theme::{Theme, size};

#[derive(Default)]
pub(super) struct Snapshots {
    band: Option<Band>,
    run: Option<Vec<Sheet>>,
    armed: bool,
}

/// A change to the surface, scale or backdrop invalidates both snapshots.
#[derive(Clone, Copy, PartialEq)]
struct Band {
    bounds: [u32; 4],
    scale: f32,
    gap: f32,
    inset: i32,
    background: Hsla,
    ink: Hsla,
}

/// A sheet's pixels in one of the two scenes, including its share of the gaps.
struct Sheet {
    id: ColId,
    previous: bool,
    x: f32,
    left: f32,
    right: f32,
}

impl Snapshots {
    pub(super) fn active(&self) -> bool {
        self.run.is_some()
    }
}

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VALERIE_GLIDE_COMPOSE").is_none_or(|v| v != "0"))
}

/// Only slide unchanged, full-height sheets. A hidden sheet crossing the
/// viewport without appearing in either scene needs a live draw.
fn sheets(before: &[Placed], after: &[Placed], vp: f32, gap: f32) -> Option<Vec<Sheet>> {
    if before.len() != after.len() {
        return None;
    }
    let mut run = Vec::new();
    let mut moves = false;
    for (a, b) in before.iter().zip(after) {
        if a.id != b.id || a.w != b.w || a.y != [0., 1.] || a.y != b.y {
            return None;
        }
        let (from, to) = (rest(a, vp), rest(b, vp));
        let shown = |x: f32| x >= -0.5 && x + b.w <= vp + 0.5;
        if !shown(from) && !shown(to) {
            if from.is_sign_negative() != to.is_sign_negative() {
                return None;
            }
            continue;
        }
        moves |= from != to;
        let previous = !shown(to);
        let x = if previous { from } else { to };
        let edge = x + b.w;
        run.push(Sheet {
            id: b.id,
            previous,
            x,
            left: if x <= 0.5 { 0.0 } else { x + gap * 0.5 },
            right: if edge >= vp - 0.5 {
                vp + 2.0 * gap
            } else {
                edge + gap * 1.5
            },
        });
    }
    moves.then_some(run)
}

impl Band {
    fn strips(self, sheets: &[Sheet], glide: &Glide) -> Vec<SlideStrip> {
        let width = self.bounds[2] as i32;
        let pixel = |v: f32| (v * self.scale).round() as i32;
        sheets
            .iter()
            .filter_map(|s| {
                let offset = pixel(glide.x(s.id)? + self.gap) - pixel(s.x + self.gap);
                let left = (pixel(s.left) - self.inset).max(-offset).max(0);
                let right = (pixel(s.right) - self.inset).min(width - offset).min(width);
                (right > left).then(|| SlideStrip {
                    previous: s.previous,
                    source: left as u32,
                    destination: (left + offset) as u32,
                    width: (right - left) as u32,
                })
            })
            .collect()
    }
}

impl Shell {
    fn band(&self, w: f32, theme: &Theme, window: &Window) -> Option<Band> {
        if !enabled()
            || self.overlay.is_some()
            || self.folder_note.is_some()
            || self.rail_drag.is_some()
            || self.keys.is_some()
            || !window.is_window_active()
            || glass::shown(theme.dark) == glass::Mode::Baked
            || crate::still::moving()
        {
            return None;
        }
        let scale = window.scale_factor();
        let pixel = |v: f32| (v * scale).round() as u32;
        // The status dots overhang the rail. Keep that sliver stationary or
        // a second copy of every dot travels with the incoming sheet.
        let left = pixel(size::RAIL_W() + size::DOT_OVER());
        let width = pixel(size::RAIL_W() + w).checked_sub(left)?;
        let height = pixel(window.viewport_size().height / px(1.) - size::BAR_H());
        Some(Band {
            bounds: [left, 0, width, height],
            scale,
            gap: size::STRIP_GAP(),
            inset: (left - pixel(size::RAIL_W())) as i32,
            background: glass::root_bg(theme.backdrop, theme.dark),
            ink: theme.bar_fg,
        })
    }

    /// Called before building the sheets. The last resting scene is the source
    /// only when its geometry still matches and the previous glide has finished.
    pub(super) fn snapshots(&mut self, placed: &[Placed], w: f32, theme: &Theme, window: &Window) {
        let band = self.band(w, theme, window);
        let same = self.snapshots.band == band && band.is_some();
        self.snapshots.band = band;
        let active = self.snapshots.active();
        if !self.glide.moving() || !same || (active && self.placed != placed) {
            self.snapshots.run = None;
        } else if self.frame_at.is_none() {
            let gap = size::STRIP_GAP();
            self.snapshots.run = sheets(&self.placed, placed, w - 2.0 * gap, gap);
        }
        if !self.present_slide(window) {
            self.snapshots.run = None;
            if active {
                window.set_surface_slide(None);
            }
        }
    }

    fn present_slide(&self, window: &Window) -> bool {
        let (Some(run), Some(band)) = (&self.snapshots.run, self.snapshots.band) else {
            return false;
        };
        window.set_surface_slide(Some(SurfaceSlide {
            bounds: band.bounds,
            background: band.background.to_rgb(),
            strips: band.strips(run, &self.glide),
            overlay: self.slide_ring(band.scale, band.ink),
        }))
    }

    /// One callback per refresh even if another notification redraws the scene.
    pub(super) fn animate(&mut self, window: &Window, cx: &Context<Self>) {
        if !self.glide.moving() {
            self.frame_at = None;
            return;
        }
        self.frame_at.get_or_insert_with(Instant::now);
        if std::mem::replace(&mut self.snapshots.armed, true) {
            return;
        }
        let shell = cx.weak_entity();
        crate::asks::note("stage");
        window.on_next_frame(move |window, cx| {
            let _ = shell.update(cx, |s, cx| s.advance(window, cx));
        });
    }

    fn advance(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.snapshots.armed = false;
        let now = Instant::now();
        let Some(last) = self.frame_at.as_mut() else {
            return;
        };
        let dt = (now - *last).as_secs_f32();
        *last = now;
        if self.glide.step(dt) && self.present_slide(window) {
            self.animate(window, cx);
        } else if let Some(Some(root)) = window.root::<Root>() {
            gpui::App::notify(cx, root.entity_id());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(id: ColId, x: f32) -> Placed {
        Placed {
            id,
            x,
            y: [0., 1.],
            w: 500.,
        }
    }

    #[test]
    fn full_width_switch_clips_both_textures_at_the_rail_and_window_edge() {
        let a = [column(0, 0.), column(1, 510.)];
        let b = [column(0, -510.), column(1, 0.)];
        let band = Band {
            bounds: [126, 0, 1034, 800],
            scale: 2.,
            gap: 10.,
            inset: 6,
            background: Hsla::default(),
            ink: Hsla::default(),
        };
        for (from, to) in [(&a, &b), (&b, &a)] {
            let run = sheets(from, to, 500., 10.).unwrap();
            let mut glide = Glide::default();
            glide.aim(from, None, true, 500.);
            glide.aim(to, None, false, 500.);
            let start = band.strips(&run, &glide);
            assert_eq!(start.len(), 1);
            assert!(start[0].previous);
            assert_eq!(start[0].width, 1034);
            glide.step(0.03);
            let mid = band.strips(&run, &glide);
            assert_eq!(mid.len(), 2);
            assert_eq!(mid[0].destination, 0);
            assert_eq!(mid[1].source, 0);
            assert_eq!(mid[1].destination + mid[1].width, 1034);
            assert!(mid[0].width < mid[1].destination);
            while glide.step(0.016) {}
            let end = band.strips(&run, &glide);
            assert_eq!(end.len(), 1);
            assert!(!end[0].previous);
            assert_eq!(end[0].width, 1034);
        }
    }

    #[test]
    fn a_sheet_between_the_endpoints_or_a_layout_change_draws_live() {
        let a = [column(0, 0.), column(1, 510.), column(2, 1020.)];
        let b = [column(0, -1020.), column(1, -510.), column(2, 0.)];
        assert!(sheets(&a, &b, 500., 10.).is_none());
        assert!(sheets(&a, &a[..2], 500., 10.).is_none());
        let mut c = [column(0, -510.), column(1, 0.), column(2, 510.)];
        c[1].w -= 1.;
        assert!(sheets(&a, &c, 500., 10.).is_none());
        c[1].w = 500.;
        c[1].y[1] = 0.5;
        assert!(sheets(&a, &c, 500., 10.).is_none());
    }
}
