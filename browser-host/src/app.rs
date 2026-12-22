//! The CEF app: Chromium's command line switches, the browser-process start, the CEF directory, zoom.

use super::*;

// ---------------------------------------------------------------------------
// the CEF app

wrap_browser_process_handler! {
    pub(crate) struct ProcessHandler;

    impl BrowserProcessHandler {
        fn on_context_initialized(&self) {
            apply_scheme(DARK.load(Ordering::Acquire));
            READY.store(true, Ordering::Release);
            emit(Event::Ready { version: format!("CEF {}", env!("CARGO_PKG_VERSION")) });
            drain();
        }
    }
}

wrap_app! {
    pub(crate) struct AppImpl;

    impl App {
        fn on_before_command_line_processing(
            &self,
            _process_type: Option<&CefString>,
            command_line: Option<&mut CommandLine>,
        ) {
            let Some(cl) = command_line else { return };
            // Off-screen rendering needs no display connection. Ozone's default
            // here is X11 (fails without $DISPLAY); its Wayland backend picked
            // the NVIDIA render node on desk (waking the dGPU) and scrolled at
            // 6 fps. Headless renders on the default EGL device (the iGPU's
            // render node) at 60 fps.
            if dmabuf_on() {
                // experiment: a real ozone backend so viz can export dmabufs
                let oz = std::env::var("VALERIE_BROWSER_OZONE").unwrap_or_else(|_| "wayland".into());
                cl.append_switch_with_value(Some(&"ozone-platform".into()), Some(&oz.as_str().into()));
                cl.append_switch_with_value(Some(&"render-node-override".into()), Some(&"/dev/dri/renderD128".into()));
            } else {
                cl.append_switch_with_value(Some(&"ozone-platform".into()), Some(&"headless".into()));
            }
            // GPU compositing, rasterization and video decode on the iGPU. Without
            // this Chromium's GPU process dies at start-up ("could not open the
            // default X display"; ANGLE wants X11 under headless ozone) and
            // everything runs in software: chrome://gpu said "Software only" for
            // compositing, rasterization, canvas, WebGL and video decode
            // (browser-perf 2026-12-07: 109-131 % CPU scrolling a long page, 55 %
            // with this). gl-egl drives Mesa through the render node, which
            // `pin_igpu` keeps on the Intel one. VALERIE_BROWSER_GL=0 turns it off.
            if std::env::var("VALERIE_BROWSER_GL").is_ok_and(|v| v == "0") {
                // software: the old behaviour
            } else {
                cl.append_switch_with_value(Some(&"use-angle".into()), Some(&"gl-egl".into()));
            }
            // no GNOME keyring / KWallet prompts: cookies are kept with Chromium's
            // basic encryption inside the profile dir
            cl.append_switch_with_value(Some(&"password-store".into()), Some(&"basic".into()));
            cl.append_switch(Some(&"no-default-browser-check".into()));
            cl.append_switch(Some(&"no-first-run".into()));
            // jksmooth (his "smooth scrolling disappeared for j/k", 2026-12-07): under a
            // real ozone backend (the dmabuf path, since iter-488) Chromium turns smooth
            // wheel scrolling off, so a j was one 64 px jump instead of ~12 steps over
            // ~190 ms; headless ozone had it on. scripts/jk-smooth.py measures it.
            cl.append_switch(Some(&SMOOTH_SCROLL_SWITCH.into()));
            // cefsoftnav (his "the browser keeps stopping", 2026-12-07): Chrome's reading
            // mode watches soft navigations (an SPA's same-page URL change) and looks up
            // the page's Chrome tab, which a CEF browser has none of: a null deref,
            // SIGSEGV in tabs::TabInterface::GetFromContents from
            // ReadAnythingSoftNavigationObserver. No soft-navigation detection, no
            // reading mode (neither is used here)
            let mut off = String::from("SoftNavigationHeuristics,SoftNavigationDetection,ReadAnythingPermanentAccessibility,ReadAnythingLocalSidePanel,ReadAnythingReadAloud,ReadAnythingWithAlgorithm,ReadAnythingDocsIntegration");
            let mut extra: Vec<String> = Vec::new();
            if let Ok(flags) = std::env::var("VALERIE_BROWSER_FLAGS") {
                for f in flags.split_whitespace() {
                    match f.trim_start_matches('-').strip_prefix("disable-features=") {
                        Some(v) => off = format!("{off},{v}"),
                        None => extra.push(f.to_string()),
                    }
                }
            }
            cl.append_switch_with_value(Some(&"disable-features".into()), Some(&off.as_str().into()));
            cl.append_switch_with_value(Some(&"disable-blink-features".into()), Some(&"SoftNavigationHeuristics".into()));
            if std::env::var_os("VALERIE_BROWSER_NO_SANDBOX").is_some() {
                cl.append_switch(Some(&"no-sandbox".into()));
            }
            {
                for f in &extra {
                    let f = f.trim_start_matches('-');
                    match f.split_once('=') {
                        Some((k, v)) => cl.append_switch_with_value(Some(&k.into()), Some(&v.into())),
                        None => cl.append_switch(Some(&f.into())),
                    }
                }
            }
        }

        fn browser_process_handler(&self) -> Option<BrowserProcessHandler> {
            Some(ProcessHandler::new())
        }
    }
}

pub(crate) fn cef_dir() -> Option<PathBuf> {
    std::env::var_os("VALERIE_CEF_DIR")
        .map(PathBuf::from)
        .or_else(|| option_env!("VALERIE_BUILD_CEF_DIR").map(PathBuf::from))
}

/// glvnd would load NVIDIA's EGL too (waking the dGPU: +14 W): name Mesa's vendor
/// file only, unless the caller already chose one. Chromium's children inherit it.

/// browserscroll: the page's frame rate cap (valerie's `PAGE_FPS`): the 240 Hz panel's,
/// not 60; CEF 151 has no upper limit with shared textures.
pub(crate) const MAX_FPS: i32 = 240;

/// `VALERIE_BROWSER_FPS` lowers that cap. A page that plays a video at 240 fps keeps a small GPU
/// too busy to draw what a key changed.
pub(crate) fn max_fps() -> i32 {
    fps_from(std::env::var("VALERIE_BROWSER_FPS").ok().as_deref())
}

fn fps_from(v: Option<&str>) -> i32 {
    v.and_then(|v| v.parse().ok())
        .map_or(MAX_FPS, |n: i32| n.clamp(1, MAX_FPS))
}

#[cfg(test)]
mod fps_tests {
    use super::*;

    #[test]
    fn the_cap_can_be_lowered_but_not_raised() {
        assert_eq!(fps_from(None), MAX_FPS);
        assert_eq!(fps_from(Some("60")), 60);
        assert_eq!(fps_from(Some("0")), 1);
        assert_eq!(fps_from(Some("999")), MAX_FPS);
        assert_eq!(fps_from(Some("fast")), MAX_FPS);
    }
}

/// The switch that keeps wheel (and so `j`/`k`) scrolling animated in every ozone backend.
pub(crate) const SMOOTH_SCROLL_SWITCH: &str = "enable-smooth-scrolling";

/// dmabuf mode: the factor from the app's CSS-px view to the device-px view CEF is given.
pub(crate) fn emul_k(scale: f32) -> f32 {
    if dmabuf_on() && scale > 0.0 { scale } else { 1.0 }
}

/// dmabuf mode: page zoom that gives the device scale CEF's wayland backend ignores
/// (zoom factor is 1.2 ^ level).
pub(crate) fn apply_zoom(host: &BrowserHost, scale: f32) {
    if dmabuf_on() {
        host.set_zoom_level(if scale > 0.0 { (scale as f64).ln() / 1.2f64.ln() } else { 0.0 });
    }
}

#[cfg(test)]
mod smooth_tests {
    #[test]
    fn smooth_scroll_switch_is_chromiums() {
        // scripts/jk-smooth.py is the behavioural check: positions per j press, dmabuf mode
        assert_eq!(super::SMOOTH_SCROLL_SWITCH, "enable-smooth-scrolling");
    }
}
