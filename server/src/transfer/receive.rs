//! Something sent to this computer: a file goes into the user's download folder, a text onto
//! the clipboard and into a file there (the next copy would lose it), with a desktop notice.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use valerie_proto::transfer::Transfer;

/// The download folder (`XDG_DOWNLOAD_DIR` of user-dirs.dirs, else `~/Downloads`).
pub fn downloads() -> PathBuf {
    let home = crate::home::dir();
    let dirs = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    let set = dirs.lines().find_map(|l| {
        let dir = l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")?;
        Some(dir.trim_matches('"').replace("$HOME", home.to_str()?))
    });
    set.map_or_else(|| home.join("Downloads"), PathBuf::from)
}

/// Puts `t` (its bytes in `data`, moved away) into `dir`; where it is now.
pub fn keep(t: &Transfer, data: &Path, dir: &Path) -> io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    if let Some(text) = &t.text {
        let when = chrono::Local::now().format("%Y-%m-%d %H%M%S");
        let from = t.from.replace('/', "_");
        let path = free(dir, &format!("Text from {from} {when}.txt"));
        std::fs::write(&path, text)?;
        return Ok(path);
    }
    let path = free(dir, &t.name);
    if std::fs::rename(data, &path).is_err() {
        // Another disk: through a hidden file, so nobody opens half of it.
        let part = dir.join(format!(".{}.part", t.id));
        std::fs::copy(data, &part)?;
        std::fs::rename(&part, &path)?;
        std::fs::remove_file(data)?;
    }
    Ok(path)
}

/// `name` in `dir`, or "name (2)", … when it is taken.
fn free(dir: &Path, name: &str) -> PathBuf {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => (stem, format!(".{ext}")),
        _ => (name, String::new()),
    };
    let numbered = (2..).map(|n| dir.join(format!("{stem} ({n}){ext}")));
    let mut names = std::iter::once(dir.join(name)).chain(numbered);
    names.find(|p| !p.exists()).expect("some number is free")
}

/// Tells the user, where there is a desktop: a text is copied too.
pub async fn tell(t: &Transfer, kept: &Path) {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let (title, body) = match &t.text {
        Some(text) => {
            let words = if copy(text).await { "Copied: " } else { "" };
            (format!("From {}", t.from), format!("{words}{}", t.name))
        }
        None => (
            format!("{} from {}", t.name, t.from),
            kept.display().to_string(),
        ),
    };
    let args = ["-a", "valerie", "-i", "valerie", &title, &body];
    let _ = Command::new("notify-send").args(args).status().await;
}

async fn copy(text: &str) -> bool {
    let child = Command::new("wl-copy").stdin(Stdio::piped()).spawn();
    let Ok(mut child) = child else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(text.as_bytes()).await;
    }
    child.wait().await.is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_name_is_numbered() {
        let dir = std::env::temp_dir().join(format!("valerie-keep-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let t = Transfer {
            name: "a.txt".into(),
            ..Transfer::default()
        };
        let names = [0, 1].map(|n| {
            std::fs::write(dir.join("data"), [n]).unwrap();
            let kept = keep(&t, &dir.join("data"), &dir).unwrap();
            assert_eq!(std::fs::read(&kept).unwrap(), [n]);
            kept.file_name().unwrap().to_str().unwrap().to_owned()
        });
        assert_eq!(names, ["a.txt", "a (2).txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
