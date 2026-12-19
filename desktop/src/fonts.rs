//! Fonts as on the phone: Geist for all text, Maple Mono NF for code, loaded from
//! VALERIE_FONT_DIRS (set by the flake's shell), plus the text rendering the daily app tuned.

use std::{borrow::Cow, collections::HashSet, env, fs, path::Path, sync::OnceLock};

use gpui::{App, Font, FontWeight, TextRenderingMode, TextRun, Window};

use crate::theme::size::TABLE_GLYPH_EM;

/// The family for all text.
pub const SANS: &str = "Geist";
/// The family for code, commands and counts.
pub const MONO: &str = "Maple Mono NF";

/// Static faces only: GPUI's text system does not drive variable axes.
const FACES: &[&str] = &[
    "Geist-Regular",
    "Geist-Medium",
    "Geist-SemiBold",
    "Geist-Bold",
    "Geist-Italic",
    "Geist-MediumItalic",
    "Geist-SemiBoldItalic",
    "Geist-BoldItalic",
    "MapleMono-NF-Regular",
    "MapleMono-NF-Medium",
    "MapleMono-NF-SemiBold",
    "MapleMono-NF-Bold",
    "MapleMono-NF-Italic",
    "MapleMono-NF-BoldItalic",
];

/// The colour emoji font, loaded only when fontconfig lacks it; vendor/gpui_linux sends
/// colour emoji clusters to it by name.
const EMOJI_FILE: &str = "NotoColorEmoji.ttf";
const EMOJI_FAMILY: &str = "Noto Color Emoji";

/// Text rendering from the daily app's A/B grid (typo.rs): gamma 1.4 and contrast 1.2 even
/// out light-on-dark and dark-on-light stems.
const TEXT_ENV: [(&str, &str); 2] = [
    ("ZED_FONTS_GAMMA", "1.4"),
    ("ZED_FONTS_GRAYSCALE_ENHANCED_CONTRAST", "1.2"),
];

/// Sets the text rendering env unless the user set it. Call first thing in main, before
/// any thread exists (set_var is only sound single-threaded).
pub fn init_env() {
    for (key, value) in TEXT_ENV {
        if env::var_os(key).is_none() {
            // SAFETY: called at the top of main, before any other thread is spawned.
            unsafe { env::set_var(key, value) };
        }
    }
}

/// Adds the faces under VALERIE_FONT_DIRS and draws text in grayscale (the subpixel path
/// assumes an RGB-striped panel and buys nothing at 2x).
pub fn load(cx: &mut App) {
    let need_emoji = !has_family(cx, EMOJI_FAMILY);
    let mut faces = Vec::new();
    let mut seen = HashSet::new();
    let dirs = env::var("VALERIE_FONT_DIRS").unwrap_or_default();
    for dir in dirs.split(':').filter(|d| !d.is_empty()) {
        load_dir(Path::new(dir), need_emoji, &mut seen, &mut faces);
    }
    if !faces.is_empty()
        && let Err(e) = cx.text_system().add_fonts(faces)
    {
        eprintln!("valerie: can't add fonts: {e:#}");
    }
    for family in [SANS, MONO] {
        if !has_family(cx, family) {
            eprintln!("valerie: font {family:?} not found (VALERIE_FONT_DIRS); using a fallback");
        }
    }
    cx.set_text_rendering_mode(TextRenderingMode::Grayscale);
    keep_advances(cx);
}

/// The sans face's advances at 1 px for printable ASCII, regular then bold, read once the faces
/// are in: widths wanted before any window lays the text out (a table's columns).
static ADVANCES: OnceLock<[[f32; 95]; 2]> = OnceLock::new();

fn keep_advances(cx: &App) {
    let system = cx.text_system();
    let face = |weight| {
        let id = system.resolve_font(&Font {
            weight,
            ..gpui::font(SANS)
        });
        let mut advances = [TABLE_GLYPH_EM; 95];
        for (a, c) in advances.iter_mut().zip(' '..='~') {
            if let Ok(size) = system.advance(id, gpui::px(100.0), c) {
                *a = f32::from(size.width) / 100.0;
            }
        }
        advances
    };
    let _ = ADVANCES.set([face(FontWeight::NORMAL), face(FontWeight::BOLD)]);
}

/// `text`'s width in the sans face at `size` px, from its characters' advances (no kerning): a
/// character past ASCII an em if wide (CJK, symbols), else 0.6 of one. Before the faces load
/// (tests), `TABLE_GLYPH_EM` a character.
pub fn sans_advance(text: &str, size: f32, bold: bool) -> f32 {
    let Some(advances) = ADVANCES.get() else {
        return text.chars().count() as f32 * TABLE_GLYPH_EM * size;
    };
    let face = &advances[usize::from(bold)];
    let em = |c: char| match c {
        ' '..='~' => face[c as usize - ' ' as usize],
        c if c as u32 >= 0x1100 => 1.0,
        _ => 0.6,
    };
    text.chars().map(em).sum::<f32>() * size
}

fn has_family(cx: &App, family: &str) -> bool {
    cx.text_system()
        .all_font_names()
        .iter()
        .any(|n| n == family)
}

/// Reads the wanted faces under `dir`, each file stem once (a package can ship a face as
/// both .ttf and .otf).
fn load_dir(
    dir: &Path,
    emoji: bool,
    seen: &mut HashSet<String>,
    out: &mut Vec<Cow<'static, [u8]>>,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();
    for path in paths {
        if path.is_dir() {
            load_dir(&path, emoji, seen, out);
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let stem = name.rsplit_once('.').map_or(name, |(s, _)| s);
        let wanted = FACES.contains(&stem) || (emoji && name == EMOJI_FILE);
        if !wanted || seen.contains(stem) {
            continue;
        }
        if let Ok(bytes) = fs::read(&path) {
            seen.insert(stem.to_string());
            out.push(Cow::Owned(bytes));
        }
    }
}

/// `text`'s width in the sans face at `size` px and `weight`, as a line lays it out.
pub fn sans_w(window: &Window, text: &str, size: f32, weight: FontWeight) -> f32 {
    if text.is_empty() {
        return 0.0;
    }
    let run = TextRun {
        len: text.len(),
        font: Font {
            weight,
            ..gpui::font(SANS)
        },
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line =
        window
            .text_system()
            .shape_line(text.to_owned().into(), gpui::px(size), &[run], None);
    f32::from(line.width)
}
