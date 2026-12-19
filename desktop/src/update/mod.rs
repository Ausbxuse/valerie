//! Live update: a newer build installed over the running binary (`scripts/run`) restarts the app
//! into it at a quiet moment (`quiet`), or at once from the palette's "Restart now"; the session
//! is saved first so drafts and windows come back.

pub mod quiet;
pub mod restart;
pub mod watch;

use std::time::{Duration, Instant};

use futures::StreamExt;
use gpui::{App, Context, Task, Window};

use quiet::{Decision, Moment};
use watch::Install;

/// The build's short git hash (`scripts/run` sets it), shown in the system bar.
#[cfg(not(feature = "live"))]
pub fn build() -> &'static str {
    option_env!("VALERIE_BUILD").unwrap_or("dev")
}

/// Isolated agent installs keep the revision next to the executable. A commit that only
/// changes docs or a test must not recompile the desktop just to change its tooltip.
#[cfg(feature = "live")]
pub fn build() -> &'static str {
    static LABEL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    LABEL.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| std::fs::read_to_string(exe.with_extension("build")).ok())
            .unwrap_or_else(|| "agent".to_owned())
    })
}

/// Whether a composer has the keyboard with text in it; asked by the shell's window.
pub type Drafting = Box<dyn Fn(&Window, &App) -> bool>;

/// Saves the session at once; called right before the exec.
pub type Save = Box<dyn Fn(&mut App)>;

pub struct Updater {
    install: Option<Install>,
    /// A newer build is installed and waits for a quiet moment.
    ready: bool,
    last_key: Instant,
    drafting: Drafting,
    save: Save,
    /// The next look for a quiet moment, while an update waits.
    check: Option<Task<()>>,
    _watch: Option<Task<()>>,
}

impl Updater {
    pub fn new(
        drafting: Drafting,
        save: Save,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let install = Install::detect();
        let watch = install.as_ref().map(|i| {
            let (tx, mut rx) = futures::channel::mpsc::unbounded();
            i.watch(tx);
            cx.spawn_in(window, async move |this, cx| {
                while rx.next().await.is_some() {
                    let gone = this.update_in(cx, |this, window, cx| this.noticed(window, cx));
                    if gone.is_err() {
                        return;
                    }
                }
            })
        });
        Updater {
            install,
            ready: false,
            last_key: Instant::now(),
            drafting,
            save,
            check: None,
            _watch: watch,
        }
    }

    /// A key was pressed: the quiet moment starts again.
    pub fn key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.last_key = Instant::now();
        if self.ready {
            self.look_after(quiet::QUIET, window, cx);
        }
    }

    /// The palette's "Restart now": into the installed build, quiet or not. Returns only when
    /// the exec failed; the next install tries again.
    pub fn restart_now(&mut self, cx: &mut Context<Self>) {
        if let Some(i) = &self.install {
            let exe = i.exe.clone();
            (self.save)(cx);
            restart(&exe);
        }
        self.ready = false;
    }

    fn noticed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.install.as_ref().is_some_and(Install::replaced) {
            #[cfg(feature = "live")]
            if std::env::var_os("VALERIE_LIVE_DIR").is_some() {
                return self.restart_now(cx);
            }
            self.ready = true;
            self.look(window, cx);
        }
    }

    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let m = Moment {
            idle: self.last_key.elapsed(),
            drafting: (self.drafting)(window, cx),
        };
        match quiet::decide(m) {
            Decision::Restart => self.restart_now(cx),
            Decision::After(d) => self.look_after(d, window, cx),
        }
    }

    fn look_after(&mut self, wait: Duration, window: &mut Window, cx: &mut Context<Self>) {
        self.check = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |this, window, cx| this.look(window, cx));
        }));
    }
}

/// Execs the build (the session is saved by then); a failed exec leaves this one running and
/// says why.
fn restart(exe: &std::path::Path) {
    let e = restart::exec(exe);
    eprintln!("live update: could not start {}: {e}", exe.display());
}
