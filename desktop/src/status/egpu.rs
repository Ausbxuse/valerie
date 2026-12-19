//! Whether this machine's NVIDIA card is asleep, awake or docked (iter-864's eGPU tag): each DRM card's
//! `device/power/runtime_status` whose `device/vendor` is NVIDIA (0x10de), read from sysfs only;
//! nothing here opens /dev/nvidia* or runs nvidia-smi, either of which would wake it. Sysfs
//! offers no change event for the attribute, so the status bar re-reads it on its own ticks.
//! `VALERIE_SYS` stands in for /sys in tests; a docked marker (`VALERIE_DOCKED_MARKER`, else
//! /etc/nixos/docked) means the card drives the displays and the tag stays off, as iter-864.

use std::path::{Path, PathBuf};

const NVIDIA: &str = "0x10de";

fn read(p: &Path) -> Option<String> {
    std::fs::read_to_string(p).ok().map(|s| s.trim().to_owned())
}

/// The NVIDIA cards' `runtime_status` files under `sys`.
fn status_files(sys: &Path) -> Vec<PathBuf> {
    let Ok(dir) = std::fs::read_dir(sys.join("class/drm")) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = dir
        .flatten()
        .filter(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.starts_with("card") && !name.contains('-')
        })
        .map(|e| e.path().join("device"))
        .filter(|d| read(&d.join("vendor")).as_deref() == Some(NVIDIA))
        .map(|d| d.join("power/runtime_status"))
        .collect();
    out.sort();
    out
}

/// The NVIDIA card's state (the battery card's GPU row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gpu {
    Asleep,
    Awake,
    /// The card drives the displays.
    Docked,
}

/// The state under `sys`; None with no NVIDIA card (and not docked).
fn mode_in(sys: &Path, docked: &Path) -> Option<Gpu> {
    let files = status_files(sys);
    if docked.exists() {
        Some(Gpu::Docked)
    } else if files.is_empty() {
        None
    } else if files
        .iter()
        .any(|f| read(f).is_some_and(|s| s != "suspended"))
    {
        Some(Gpu::Awake)
    } else {
        Some(Gpu::Asleep)
    }
}

/// This machine's NVIDIA card's state.
pub fn mode() -> Option<Gpu> {
    let var = |k: &str, d: &str| PathBuf::from(std::env::var(k).unwrap_or_else(|_| d.into()));
    mode_in(
        &var("VALERIE_SYS", "/sys"),
        &var("VALERIE_DOCKED_MARKER", "/etc/nixos/docked"),
    )
}

/// This machine's NVIDIA card is awake.
pub fn awake() -> bool {
    mode() == Some(Gpu::Awake)
}

#[cfg(test)]
mod tests {
    use super::{Gpu, mode_in};
    use std::fs;
    use std::path::Path;

    /// Awake under `sys`: some NVIDIA card is not suspended, and not docked.
    fn awake_in(sys: &Path, docked: &Path) -> bool {
        mode_in(sys, docked) == Some(Gpu::Awake)
    }

    fn card(sys: &std::path::Path, name: &str, vendor: &str, status: &str) {
        let d = sys.join("class/drm").join(name).join("device");
        fs::create_dir_all(d.join("power")).unwrap();
        fs::write(d.join("vendor"), format!("{vendor}\n")).unwrap();
        fs::write(d.join("power/runtime_status"), format!("{status}\n")).unwrap();
    }

    #[test]
    fn only_an_awake_nvidia_card_undocked() {
        let t = std::env::temp_dir().join(format!("valerie-egpu-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let docked = t.join("docked");
        card(&t, "card0", "0x8086", "active");
        assert!(!awake_in(&t, &docked), "Intel only");
        card(&t, "card1", "0x10de", "suspended");
        card(&t, "card1-DP-1", "0x10de", "active");
        assert!(
            !awake_in(&t, &docked),
            "NVIDIA asleep; a connector isn't a card"
        );
        card(&t, "card1", "0x10de", "active");
        assert!(awake_in(&t, &docked), "NVIDIA awake");
        fs::write(&docked, "").unwrap();
        assert!(!awake_in(&t, &docked), "docked");
        assert_eq!(mode_in(&t, &docked), Some(Gpu::Docked));
        fs::remove_dir_all(&t).unwrap();
    }
}
