//! valerie-browser, the browser columns' host process: CEF (Chromium, through cef-rs) does
//! everything a browser does; this file only bridges its off-screen rendering and input to
//! valerie's pipe protocol (`browser-wire`).
//!
//! valerie-browser: one process (plus Chromium's own children) holding every
//! browser column of one valerie. Commands come in on stdin, events and BGRA
//! frames go out on stdout (browser-wire). CEF runs its message loop on the main
//! thread; a reader thread queues commands and posts a task to run them there; a
//! writer thread sends events, and only the newest frame per browser, so a slow
//! reader drops frames instead of stalling Chromium.
//!
//! Environment: VALERIE_BROWSER_PROFILE (the profile dir; cookies and cache),
//! VALERIE_BROWSER_DARK=1 (start dark), VALERIE_CEF_DIR (overrides the CEF dir
//! baked in at build time), VALERIE_BROWSER_NO_SANDBOX=1 (no renderer sandbox,
//! for kernels without unprivileged user namespaces).

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap, VecDeque},
    io::{self, BufReader, BufWriter},
    path::PathBuf,
    sync::{
        Arc, Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use browser_wire::{self as wire, Button, Cmd, Event, Id, KeyKind};
use cef::{args::Args, *};


mod app;
mod cmds;
mod dmabuf;
mod handlers;
mod inbox;
mod out;
mod platform;
mod render;
mod view;

use app::*;
use cmds::*;
use dmabuf::*;
use handlers::*;
use inbox::*;
use out::*;
use platform::*;
use render::*;
use view::*;

// ours, over cef's types of the same names
use handlers::Display;
use view::View;

fn main() -> std::process::ExitCode {
    pin_igpu();
    hide_dgpu();
    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);
    let args = Args::new();
    let is_browser = args
        .as_cmd_line()
        .map(|cl| cl.has_switch(Some(&"type".into())) == 0)
        .unwrap_or(true);
    let mut app = AppImpl::new();
    // Chromium's renderer/GPU/utility children are this same binary
    let code = execute_process(Some(args.as_main_args()), Some(&mut app), std::ptr::null_mut());
    if !is_browser {
        return (code.clamp(0, 255) as u8).into();
    }

    DARK.store(std::env::var("VALERIE_BROWSER_DARK").is_ok_and(|v| v == "1"), Ordering::Release);
    let profile = profile();
    let settings = settings(&profile);

    std::thread::spawn(writer);
    if initialize(Some(args.as_main_args()), Some(&settings), Some(&mut app), std::ptr::null_mut()) != 1 {
        emit(Event::Error {
            msg: format!(
                "CEF did not start (is another valerie using the profile {}?)",
                profile.display()
            ),
        });
        std::thread::sleep(Duration::from_millis(200));
        return 1.into();
    }
    replay();
    std::thread::spawn(reader);
    if dmabuf_on() {
        std::thread::spawn(dmabuf_watchdog);
    }
    run_message_loop();
    shutdown();
    0.into()
}

/// The profile dir (cookies, cache), without the per-host zoom Chromium saved last run
/// (it would stack on ours: `strip_host_zoom`).
fn profile() -> PathBuf {
    let profile: PathBuf = std::env::var_os("VALERIE_BROWSER_PROFILE").map(PathBuf::from).unwrap_or_else(|| {
        let base = std::env::var_os("XDG_STATE_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/state"));
        base.join("valerie/browser")
    });
    let _ = std::fs::create_dir_all(&profile);
    // the zoom Chromium saved per host last run would stack on ours (`strip_host_zoom`)
    let prefs = profile.join("Default/Preferences");
    if let Some(text) = std::fs::read_to_string(&prefs).ok().and_then(|t| wire::strip_host_zoom(&t)) {
        let _ = std::fs::write(&prefs, text);
    }
    profile
}

/// CEF's settings: off-screen, the profile's cache and log, the CEF dir's resources.
fn settings(profile: &std::path::Path) -> Settings {
    let p = |s: &std::path::Path| CefString::from(s.to_string_lossy().as_ref());

    let mut settings = Settings {
        windowless_rendering_enabled: 1,
        no_sandbox: std::env::var_os("VALERIE_BROWSER_NO_SANDBOX").is_some() as _,
        root_cache_path: p(profile),
        cache_path: p(&profile.join("default")),
        persist_session_cookies: 1,
        log_file: p(&profile.join("cef.log")),
        log_severity: LogSeverity::WARNING,
        background_color: 0xFFFF_FFFF,
        ..Default::default()
    };
    if let Some(dir) = cef_dir() {
        settings.resources_dir_path = p(&dir);
        settings.locales_dir_path = p(&dir.join("locales"));
    }

    settings
}

/// After the dmabuf path fell back to this one: the commands so far, again.
fn replay() {
    if let Some(path) = std::env::var_os("VALERIE_BROWSER_REPLAY") {
        // the dmabuf path fell back to this one: the commands so far, again
        if let Ok(text) = std::fs::read_to_string(&path) {
            let mut r = BufReader::new(text.as_bytes());
            while let Ok(Some(c)) = wire::read_cmd(&mut r) {
                inbox().lock().unwrap().push_back(c);
            }
        }
        let _ = std::fs::remove_file(&path);
    }
}
