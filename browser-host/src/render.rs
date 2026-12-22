//! The off-screen render handler: view size, screen info, popups, paints (CPU and dmabuf), cursors.

use super::*;

wrap_render_handler! {
    pub(crate) struct Render {
        h: H,
    }

    impl RenderHandler {
        fn view_rect(&self, _browser: Option<&mut Browser>, rect: Option<&mut Rect>) {
            if let Some(rect) = rect {
                let v = self.h.view.lock().unwrap();
                rect.x = 0;
                rect.y = 0;
                // dmabuf mode: Chromium's wayland ozone ignores the device scale factor
                // (a frame is the view's size, devicePixelRatio 1), so the view is the
                // device-pixel size and page zoom supplies the scale (`apply_zoom`)
                let k = emul_k(v.scale);
                rect.width = ((v.w as f32 * k).round() as i32).max(1) as _;
                rect.height = ((v.h as f32 * k).round() as i32).max(1) as _;
            }
        }

        fn screen_info(&self, _browser: Option<&mut Browser>, info: Option<&mut ScreenInfo>) -> ::std::os::raw::c_int {
            let Some(info) = info else { return 0 };
            let v = self.h.view.lock().unwrap();
            info.device_scale_factor = if dmabuf_on() { 1.0 } else if v.scale > 0.0 { v.scale } else { 1.0 };
            if dmabuf_on() {
                let k = emul_k(v.scale);
                let r = Rect { x: 0, y: 0, width: ((v.w as f32 * k).round() as i32).max(1) as _, height: ((v.h as f32 * k).round() as i32).max(1) as _ };
                info.rect = r.clone();
                info.available_rect = r;
                info.depth = 24;
                info.depth_per_component = 8;
            }
            1
        }

        fn on_popup_show(&self, _browser: Option<&mut Browser>, show: ::std::os::raw::c_int) {
            let mut v = self.h.view.lock().unwrap();
            if show == 0 {
                v.popup = None;
                v.popup_px.clear();
                if side_socket().is_some() {
                    emit(Event::PopupGone { id: self.h.id });
                }
                if !v.page.is_empty() {
                    let px = v.compose();
                    emit_frame(self.h.id, v.pw, v.ph, px);
                }
            }
        }

        fn on_popup_size(&self, _browser: Option<&mut Browser>, rect: Option<&Rect>) {
            if let Some(r) = rect {
                self.h.view.lock().unwrap().popup = Some(r.clone());
            }
        }

        fn on_accelerated_paint(
            &self,
            _browser: Option<&mut Browser>,
            type_: PaintElementType,
            dirty_rects: Option<&[Rect]>,
            info: Option<&AcceleratedPaintInfo>,
        ) {
            let Some(i) = info else { return };
            if std::env::var_os("VALERIE_BROWSER_TEST_NOFRAMES").is_some() {
                return; // test hook: the watchdog must restart on the CPU path
            }
            let n = ACCEL_FRAMES.fetch_add(1, Ordering::Relaxed) + 1;
            dmabuf_log(n, i);
            let (w, h) = (i.extra.visible_rect.width.max(0) as u32, i.extra.visible_rect.height.max(0) as u32);
            let Some(p) = i.planes.first().filter(|_| i.plane_count >= 1 && i.modifier == 0 && w > 0 && h > 0) else {
                return;
            };
            // slice 2: hand the dmabuf to valerie over the side socket (SCM_RIGHTS dups
            // the fd inside this call; CEF takes the texture back when we return)
            if let Some(sock) = side_socket() {
                let (kind, rect) = if type_ == PaintElementType::VIEW {
                    (0, [0; 4])
                } else {
                    let v = self.h.view.lock().unwrap();
                    let r = v.popup.clone().unwrap_or_default();
                    (1, [r.x, r.y, w as i32, h as i32])
                };
                let m = wire::dmabuf::DmabufMsg {
                    id: self.h.id,
                    kind,
                    w,
                    h,
                    stride: p.stride,
                    offset: p.offset as u32,
                    format: wire::dmabuf::FOURCC_XRGB8888,
                    modifier: i.modifier,
                    seq: n,
                    rect,
                };
                if wire::dmabuf::send_frame(sock, &m, p.fd).is_ok() {
                    SENT.fetch_add(1, Ordering::Relaxed);
                }
                return;
            }
            // no side socket (browser-drive, tests): read the linear dmabuf back into the CPU path
            let mut px = Vec::new();
            if dmabuf_read(p.fd, p.offset as usize, p.stride as usize, w as usize, h as usize, &mut px) {
                paint_view(&self.h, type_, dirty_rects, &px, w, h);
            }
        }

        fn on_paint(
            &self,
            _browser: Option<&mut Browser>,
            type_: PaintElementType,
            dirty_rects: Option<&[Rect]>,
            buffer: *const u8,
            width: ::std::os::raw::c_int,
            height: ::std::os::raw::c_int,
        ) {
            if buffer.is_null() || width <= 0 || height <= 0 {
                return;
            }
            let n = width as usize * height as usize * 4;
            // SAFETY: CEF hands a w*h BGRA buffer valid for this call
            let src = unsafe { std::slice::from_raw_parts(buffer, n) };
            paint_view(&self.h, type_, dirty_rects, src, width as u32, height as u32);
        }

        fn on_virtual_keyboard_requested(&self, _browser: Option<&mut Browser>, input_mode: TextInputMode) {
            if input_mode != TextInputMode::NONE {
                return emit(Event::Editable { id: self.h.id, on: true });
            }
            // nothing is focused, or a key trap is (keytrap.js): only the page can tell
            with_host(self.h.id, |b, _, _| {
                if let Some(f) = b.main_frame() {
                    f.execute_java_script(Some(&"window.__vtrap&&window.__vtrap();".into()), Some(&"valerie://keytrap".into()), 0);
                }
            });
        }
    }
}

pub(crate) fn cursor_name(t: CursorType) -> &'static str {
    if t == CursorType::HAND {
        "hand"
    } else if t == CursorType::IBEAM || t == CursorType::VERTICALTEXT {
        "text"
    } else if t == CursorType::WAIT || t == CursorType::PROGRESS {
        "wait"
    } else if t == CursorType::CROSS {
        "cross"
    } else if t == CursorType::NOTALLOWED || t == CursorType::NODROP {
        "not_allowed"
    } else if t == CursorType::GRAB || t == CursorType::MOVE {
        "grab"
    } else if t == CursorType::GRABBING {
        "grabbing"
    } else if t == CursorType::EASTWESTRESIZE || t == CursorType::COLUMNRESIZE {
        "resize_x"
    } else if t == CursorType::NORTHSOUTHRESIZE || t == CursorType::ROWRESIZE {
        "resize_y"
    } else {
        "pointer"
    }
}
