//! Keeps a suspended discrete GPU asleep: before gpui starts, the Vulkan loader and GLVND are
//! limited to the boot GPU's driver when that GPU is not NVIDIA, as iter-864's app/gpu.rs did.
//! gpui_wgpu enumerates every Vulkan and GL adapter before it picks the compositor's; enumerating
//! loads the NVIDIA ICD and EGL vendor library, which open /dev/nvidia* and resume a card in
//! D3cold. Left alone when NVIDIA is mutter's preferred primary (it composes there), when the
//! user set `VK_LOADER_DRIVERS_SELECT` / `__EGL_VENDOR_LIBRARY_FILENAMES`, or with
//! `VALERIE_ALLOW_DGPU=1`. A window that fails to open steered re-runs the app unsteered once.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

const NVIDIA: &str = "0x10de";

/// The variables this process set (none: left alone).
#[derive(Debug, Default, Clone)]
pub struct Steering {
    vk_select: Option<String>,
    egl_vendor: Option<String>,
}

impl Steering {
    pub fn steered(&self) -> bool {
        self.vk_select.is_some() || self.egl_vendor.is_some()
    }
}

/// Where the kernel's and udev's views live (a fake tree in tests).
struct Roots {
    pci: PathBuf,
    drm: PathBuf,
    udev: PathBuf,
}

impl Default for Roots {
    fn default() -> Self {
        Roots {
            pci: "/sys/bus/pci/devices".into(),
            drm: "/sys/class/drm".into(),
            udev: "/run/udev/data".into(),
        }
    }
}

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_default().trim().to_string()
}

/// Vendor of the display device marked boot_vga=1 (the one the panel hangs off).
fn primary_vendor(roots: &Roots) -> Option<String> {
    fs::read_dir(&roots.pci).ok()?.flatten().find_map(|dev| {
        let p = dev.path();
        let display = read(&p.join("class")).starts_with("0x03");
        (display && read(&p.join("boot_vga")) == "1").then(|| read(&p.join("vendor")))
    })
}

/// An NVIDIA DRM card carries udev's `mutter-device-preferred-primary` tag (the user's
/// `docked` boot profile): mutter composes there, so an iGPU-only client could not show.
fn nvidia_is_mutter_primary(roots: &Roots) -> bool {
    let Ok(rd) = fs::read_dir(&roots.drm) else {
        return false;
    };
    rd.flatten().any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.starts_with("card") || name.contains('-') {
            return false;
        }
        let p = e.path();
        let db = roots.udev.join(format!("c{}", read(&p.join("dev"))));
        read(&p.join("device/vendor")) == NVIDIA
            && fs::read_to_string(db).is_ok_and(|d| {
                d.lines()
                    .any(|l| l.trim() == "G:mutter-device-preferred-primary")
            })
    })
}

/// The Vulkan driver glob for the boot GPU's vendor; None leaves the loader alone.
fn driver_glob(vendor: Option<&str>) -> Option<&'static str> {
    match vendor {
        Some("0x8086") => Some("*intel*"),
        Some("0x1002") => Some("*radeon*"),
        _ => None,
    }
}

fn mesa_egl_vendor_file() -> Option<String> {
    let dirs = env::var("__EGL_VENDOR_LIBRARY_DIRS").unwrap_or_default();
    let fixed = [
        "/run/opengl-driver/share/glvnd/egl_vendor.d",
        "/usr/share/glvnd/egl_vendor.d",
        "/etc/glvnd/egl_vendor.d",
    ];
    dirs.split(':')
        .filter(|d| !d.is_empty())
        .chain(fixed)
        .map(|d| Path::new(d).join("50_mesa.json"))
        .find(|p| p.exists())
        .map(|p| p.to_string_lossy().into_owned())
}

fn decide(roots: &Roots) -> Option<&'static str> {
    if env::var_os("VALERIE_ALLOW_DGPU").is_some() || nvidia_is_mutter_primary(roots) {
        return None;
    }
    driver_glob(primary_vendor(roots).as_deref())
}

/// `MESA_VK_WSI_DEBUG` with `nowlts` added; None: it is there already.
fn untimed(cur: Option<&str>) -> Option<String> {
    let cur = cur.map(str::trim).filter(|c| !c.is_empty());
    match cur {
        Some(c) if c.split(',').any(|f| f.trim() == "nowlts") => None,
        Some(c) => Some(format!("{c},nowlts")),
        None => Some("nowlts".into()),
    }
}

/// Mesa's Wayland WSI dates each commit with the next vblank, and GNOME sometimes never repaints
/// for a frame presented early: no frame callback for ~1.2 s or until a key, so a window switch
/// stood still on its first frame (iter-864's switch240d). Call before any thread exists.
pub fn no_commit_times() {
    if let Some(v) = untimed(env::var("MESA_VK_WSI_DEBUG").ok().as_deref()) {
        // SAFETY: called at the top of main, before gpui or any other thread exists.
        unsafe { env::set_var("MESA_VK_WSI_DEBUG", v) };
    }
}

/// Call first thing in main, before any thread exists (it sets process variables).
pub fn steer() -> Steering {
    let mut s = Steering::default();
    let Some(glob) = decide(&Roots::default()) else {
        return s;
    };
    // SAFETY: called at the top of main, before gpui or any other thread exists.
    unsafe {
        if env::var_os("VK_LOADER_DRIVERS_SELECT").is_none() {
            env::set_var("VK_LOADER_DRIVERS_SELECT", glob);
            s.vk_select = Some(glob.into());
        }
        if env::var_os("__EGL_VENDOR_LIBRARY_FILENAMES").is_none()
            && let Some(f) = mesa_egl_vendor_file()
        {
            env::set_var("__EGL_VENDOR_LIBRARY_FILENAMES", &f);
            s.egl_vendor = Some(f);
        }
    }
    s
}

/// Runs this binary again with the steering lifted, once (`VALERIE_STEER_RETRY` stops a
/// second try). Returns only when there is nothing to retry or the exec failed.
pub fn retry_unsteered(s: &Steering) {
    use std::os::unix::process::CommandExt;
    if !s.steered() || env::var_os("VALERIE_STEER_RETRY").is_some() {
        return;
    }
    let Ok(exe) = env::current_exe() else { return };
    // Re-enter the Nix wrapper so the retry can also resolve host Vulkan drivers.
    let mut c = std::process::Command::new(crate::cli::launcher(&exe));
    c.args(env::args_os().skip(1))
        .env("VALERIE_ALLOW_DGPU", "1")
        .env("VALERIE_STEER_RETRY", "1");
    if s.vk_select.is_some() {
        c.env_remove("VK_LOADER_DRIVERS_SELECT");
    }
    if s.egl_vendor.is_some() {
        c.env_remove("__EGL_VENDOR_LIBRARY_FILENAMES");
    }
    eprintln!("valerie: re-running without GPU steering: {}", c.exec());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(p: PathBuf, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, format!("{s}\n")).unwrap();
    }

    /// desk's shape: Intel boots the panel, NVIDIA card1; `nv_primary` tags card1 for mutter.
    fn fake(tag: &str, nv_primary: bool) -> (PathBuf, Roots) {
        let root = env::temp_dir().join(format!("valerie-gpu-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let r = Roots {
            pci: root.join("pci"),
            drm: root.join("drm"),
            udev: root.join("udev"),
        };
        for (pci, vendor, boot, card, dev) in [
            ("0000:00:02.0", "0x8086", "1", "card0", "226:0"),
            ("0000:01:00.0", NVIDIA, "0", "card1", "226:1"),
        ] {
            put(r.pci.join(pci).join("class"), "0x030000");
            put(r.pci.join(pci).join("vendor"), vendor);
            put(r.pci.join(pci).join("boot_vga"), boot);
            put(r.drm.join(card).join("device/vendor"), vendor);
            put(r.drm.join(card).join("dev"), dev);
        }
        put(r.drm.join("card1-HDMI-A-1/status"), "connected");
        let tag = if nv_primary {
            "G:mutter-device-preferred-primary"
        } else {
            "G:seat"
        };
        put(r.udev.join("c226:1"), tag);
        (root, r)
    }

    #[test]
    fn mesas_commit_times_are_off_its_other_flags_kept() {
        assert_eq!(untimed(None).as_deref(), Some("nowlts"));
        assert_eq!(untimed(Some("noshm")).as_deref(), Some("noshm,nowlts"));
        assert_eq!(untimed(Some("noshm,nowlts")), None);
    }

    #[test]
    fn an_intel_boot_gpu_limits_the_drivers_to_intel() {
        let (root, r) = fake("a", false);
        assert_eq!(primary_vendor(&r).as_deref(), Some("0x8086"));
        assert!(
            !nvidia_is_mutter_primary(&r),
            "a display on NVIDIA alone keeps steering"
        );
        assert_eq!(decide(&r), Some("*intel*"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn nvidia_as_mutters_primary_leaves_every_driver() {
        let (root, r) = fake("b", true);
        assert!(nvidia_is_mutter_primary(&r));
        assert_eq!(decide(&r), None);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn only_intel_and_amd_boot_gpus_are_steered() {
        assert_eq!(driver_glob(Some("0x1002")), Some("*radeon*"));
        assert_eq!(driver_glob(Some(NVIDIA)), None);
        assert_eq!(driver_glob(None), None);
        assert!(!Steering::default().steered());
    }
}
