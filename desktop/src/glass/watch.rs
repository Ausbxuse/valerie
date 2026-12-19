//! Waits for GNOME's wallpaper to change (`gsettings monitor`, blocked on its output, so
//! nothing runs while idle) and has the glass rebaked. Not started for VALERIE_WALLPAPER.

use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
};

use gpui::App;

pub fn start(cx: &mut App) {
    if std::env::var_os("VALERIE_WALLPAPER").is_some() {
        return;
    }
    let (tx, rx) = async_channel::unbounded::<()>();
    std::thread::spawn(move || {
        let mut cmd = Command::new("gsettings");
        cmd.args(["monitor", "org.gnome.desktop.background"]);
        cmd.stdout(Stdio::piped()).stderr(Stdio::null());
        // the monitor ends with this thread, which lives as long as the app
        crate::child::dies_with_app(&mut cmd);
        let Ok(mut child) = cmd.spawn() else { return };
        if let Some(out) = child.stdout.take() {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if line.starts_with("picture-uri") && tx.send_blocking(()).is_err() {
                    break;
                }
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    });
    cx.spawn(async move |cx| {
        while rx.recv().await.is_ok() {
            cx.update(super::forget);
        }
    })
    .detach();
}
