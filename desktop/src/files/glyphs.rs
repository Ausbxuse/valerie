//! A row's Nerd Font glyph by file name (yazi's default icons), drawn in one quiet grey: the
//! shape tells the type.

pub const DIR: char = '\u{f07b}';
pub const DIR_LINK: char = '\u{f482}';
/// A symlink whose target is gone.
pub const LINK_BROKEN: char = '\u{f481}';

pub fn for_name(name: &str) -> char {
    let lower = name.to_ascii_lowercase();
    match lower.as_str() {
        "cargo.toml" | "cargo.lock" => return '\u{e7a8}',
        "flake.nix" | "flake.lock" => return '\u{f313}',
        "justfile" | "makefile" | "cmakelists.txt" => return '\u{e779}',
        "license" | "license.md" | "copying" => return '\u{e60a}',
        "readme" | "readme.md" => return '\u{f00ba}',
        ".gitignore" | ".gitattributes" | ".gitmodules" => return '\u{f02a2}',
        "dockerfile" => return '\u{f0868}',
        ".envrc" | ".env" => return '\u{f462}',
        _ => {}
    }
    let ext = match lower.rfind('.') {
        Some(0) | None => "",
        Some(i) => &lower[i + 1..],
    };
    by_ext(ext)
}

fn by_ext(ext: &str) -> char {
    match ext {
        "rs" => '\u{e7a8}',
        "md" | "markdown" => '\u{f48a}',
        "toml" | "conf" | "ini" | "cfg" => '\u{e615}',
        "typ" => '\u{f0219}',
        "pdf" => '\u{f1c1}',
        "jpg" | "jpeg" | "png" | "webp" | "gif" | "bmp" | "avif" | "tif" | "tiff" | "ico"
        | "heic" => '\u{f1c5}',
        "svg" => '\u{f0721}',
        "webm" | "mp4" | "mkv" | "mov" | "avi" | "m4v" => '\u{f1c8}',
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => '\u{f001}',
        "nix" => '\u{f313}',
        "lua" => '\u{e620}',
        "py" => '\u{e606}',
        "js" | "mjs" | "cjs" => '\u{e74e}',
        "ts" | "tsx" | "mts" => '\u{e628}',
        "json" | "jsonc" => '\u{e60b}',
        "html" | "htm" => '\u{e736}',
        "css" | "scss" => '\u{e749}',
        "sh" | "bash" | "zsh" | "fish" => '\u{e795}',
        "c" => '\u{e61e}',
        "h" | "hpp" => '\u{f0fd}',
        "cpp" | "cc" | "cxx" => '\u{e61d}',
        "go" => '\u{e627}',
        "yaml" | "yml" => '\u{e6a8}',
        "lock" => '\u{f023}',
        "txt" | "log" => '\u{f15c}',
        "patch" | "diff" => '\u{f440}',
        "zip" | "tar" | "gz" | "tgz" | "xz" | "zst" | "bz2" | "7z" | "rar" => '\u{f410}',
        "ttf" | "otf" | "woff" | "woff2" => '\u{e659}',
        "vim" => '\u{e62b}',
        _ => '\u{f15b}',
    }
}

#[cfg(test)]
mod tests {
    use super::for_name;

    #[test]
    fn names_beat_extensions() {
        assert_eq!(for_name("spring.rs"), '\u{e7a8}');
        assert_eq!(for_name("Cargo.toml"), '\u{e7a8}');
        assert_eq!(for_name("PHOTO.JPG"), '\u{f1c5}');
        assert_eq!(for_name(".hidden"), '\u{f15b}');
    }
}
