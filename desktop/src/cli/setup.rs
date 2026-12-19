//! `valerie setup`: the launcher for an install that has none (iter-864 app/setup.rs): the
//! desktop entry and the icon under the user's XDG data folder, `Exec` the absolute path of this
//! binary (a bare `valerie` is on PATH only in shells that sourced Nix's profile), so the app
//! grid, the dock and "Open With" start it. The server runs on hub1, so no service is written
//! here (the NixOS module has it). `--print` shows the files; `--remove` takes them away.

use std::path::{Path, PathBuf};

/// The app's icon (dist/valerie.svg), written as the scalable hicolor icon.
const ICON: &str = include_str!("../../../dist/valerie.svg");

/// The desktop entry, as package.nix's makeDesktopItem writes it, starting `bin`.
pub fn entry(bin: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Valerie\nGenericName=Agents\n\
         Comment=Chat with your coding agents\nExec={b}\nTryExec={b}\nIcon=valerie\n\
         Categories=Development;Utility;\nStartupNotify=false\nStartupWMClass=valerie\n",
        b = bin.display()
    )
}

/// The command the launcher runs: this binary, or the nix wrapper around it
/// (`bin/.valerie-wrapped` is started by `bin/valerie`, which sets the fonts and PATH).
pub fn launcher(exe: &Path) -> PathBuf {
    let name = exe.file_name().and_then(|n| n.to_str()).unwrap_or("");
    match name
        .strip_prefix('.')
        .and_then(|n| n.strip_suffix("-wrapped"))
    {
        Some(real) => exe.with_file_name(real),
        None => exe.to_path_buf(),
    }
}

fn data_home() -> PathBuf {
    let set = std::env::var_os("XDG_DATA_HOME").filter(|v| !v.is_empty());
    let home = || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share");
    set.map(PathBuf::from).unwrap_or_else(home)
}

fn write(path: &Path, text: &str, dry: bool) -> std::io::Result<()> {
    if dry {
        println!("# {}\n{text}", path.display());
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::config::write_atomic(path, text)?;
    println!("wrote {}", path.display());
    Ok(())
}

/// `valerie setup [--print] | --remove`; its exit status.
pub fn run(args: &[String]) -> i32 {
    let flag = |f: &str| args.iter().any(|a| a == f);
    let data = data_home();
    let desktop = data.join("applications/valerie.desktop");
    let icon = data.join("icons/hicolor/scalable/apps/valerie.svg");
    if flag("--remove") {
        for p in [&desktop, &icon] {
            if std::fs::remove_file(p).is_ok() {
                println!("removed {}", p.display());
            }
        }
        return 0;
    }
    let exe = match std::env::current_exe() {
        Ok(e) => launcher(&e),
        Err(e) => {
            eprintln!("valerie setup: where am I? {e}");
            return 1;
        }
    };
    let dry = flag("--print");
    let done = write(&desktop, &entry(&exe), dry).and_then(|()| write(&icon, ICON, dry));
    match done {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("valerie setup: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entry_starts_this_binary_by_its_absolute_path() {
        let e = entry(Path::new("/nix/store/a-valerie/bin/valerie"));
        assert!(
            e.contains("\nExec=/nix/store/a-valerie/bin/valerie\n"),
            "{e}"
        );
        assert!(e.contains("\nTryExec=/nix/store/a-valerie/bin/valerie\n"));
        assert!(e.contains("StartupWMClass=valerie"), "the window's app id");
    }

    #[test]
    fn the_nix_wrapper_is_what_the_launcher_runs() {
        let w = launcher(Path::new("/nix/store/a/bin/.valerie-wrapped"));
        assert_eq!(w, Path::new("/nix/store/a/bin/valerie"));
        let plain = Path::new("/home/u/.local/share/valerie-new/valerie");
        assert_eq!(launcher(plain), plain);
    }
}
