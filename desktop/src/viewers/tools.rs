//! Where the viewers' outside programs are: pdfium's library, ffmpeg and ffprobe, mpv, typst.
//! The flake's shell names each in `VALERIE_BUILD_*`, read at run time, else as baked in at build
//! time; a program not named there is looked up on `PATH`.

use std::path::PathBuf;

fn named(var: &str, baked: Option<&'static str>) -> Option<PathBuf> {
    let at = std::env::var_os(var).map(PathBuf::from);
    at.or_else(|| baked.map(PathBuf::from))
        .filter(|p| p.exists())
}

/// `libpdfium.so`; `None` lets pdfium-render try the system's.
pub fn pdfium() -> Option<PathBuf> {
    named("VALERIE_BUILD_PDFIUM", option_env!("VALERIE_BUILD_PDFIUM"))
}

pub fn ffmpeg() -> PathBuf {
    named("VALERIE_BUILD_FFMPEG", option_env!("VALERIE_BUILD_FFMPEG"))
        .unwrap_or_else(|| "ffmpeg".into())
}

/// ffprobe sits beside ffmpeg in the same package.
pub fn ffprobe() -> PathBuf {
    let ffmpeg = ffmpeg();
    match ffmpeg.parent() {
        Some(dir) if ffmpeg.is_absolute() => dir.join("ffprobe"),
        _ => "ffprobe".into(),
    }
}

pub fn mpv() -> PathBuf {
    named("VALERIE_BUILD_MPV", option_env!("VALERIE_BUILD_MPV")).unwrap_or_else(|| "mpv".into())
}

pub fn typst() -> PathBuf {
    named("VALERIE_BUILD_TYPST", option_env!("VALERIE_BUILD_TYPST"))
        .unwrap_or_else(|| "typst".into())
}
