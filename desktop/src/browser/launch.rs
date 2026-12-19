//! How the CEF host is started: which `valerie-browser` binary, whether CEF's sandbox can
//! run on this kernel (else `--no-sandbox`), its profile, theme and environment.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const BINARY: &str = "valerie-browser";

/// Where the binary may be, in the order looked.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Places {
    /// `VALERIE_BROWSER`: when set, the only place looked.
    pub named: Option<PathBuf>,
    /// The one baked in at build time (the nix package's `VALERIE_BUILD_BROWSER`).
    pub built: Option<PathBuf>,
    /// The folder of valerie's own binary.
    pub beside: Option<PathBuf>,
    pub path: Option<OsString>,
}

impl Places {
    pub fn here() -> Self {
        Places {
            named: std::env::var_os("VALERIE_BROWSER").map(PathBuf::from),
            built: option_env!("VALERIE_BUILD_BROWSER").map(PathBuf::from),
            beside: std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(Path::to_path_buf)),
            path: std::env::var_os("PATH"),
        }
    }
}

pub fn find_binary(places: &Places, is_file: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    if let Some(named) = &places.named {
        return is_file(named).then(|| named.clone());
    }
    let beside = places.beside.as_ref().map(|dir| dir.join(BINARY));
    let on_path = places
        .path
        .iter()
        .flat_map(std::env::split_paths)
        .map(|dir| dir.join(BINARY));
    let candidates = places.built.clone().into_iter().chain(beside);
    candidates.chain(on_path).find(|p| is_file(p))
}

/// Why the unprivileged user namespace CEF's sandbox needs is unavailable (`read`: a
/// /proc/sys file's trimmed text). A nix-built host has no setuid `chrome-sandbox` and no
/// AppArmor profile, so Ubuntu 23.10+ denies it.
pub fn userns_blocked(read: impl Fn(&str) -> Option<String>) -> Option<&'static str> {
    let is = |path: &str, v: &str| read(path).is_some_and(|got| got == v);
    if is("/proc/sys/user/max_user_namespaces", "0") {
        return Some("user.max_user_namespaces is 0");
    }
    if is("/proc/sys/kernel/unprivileged_userns_clone", "0") {
        return Some("kernel.unprivileged_userns_clone is 0");
    }
    if is(
        "/proc/sys/kernel/apparmor_restrict_unprivileged_userns",
        "1",
    ) {
        return Some("AppArmor restricts unprivileged user namespaces");
    }
    None
}

/// No sandbox when asked (`VALERIE_BROWSER_NO_SANDBOX`) or when the kernel blocks it, unless
/// `VALERIE_BROWSER_SANDBOX` insists (then a failed start is the answer).
pub fn no_sandbox(asked: bool, insist: bool, blocked: Option<&str>) -> bool {
    asked || (!insist && blocked.is_some())
}

/// The host's command: stdin and stdout are the wire, stderr (Chromium's chatter) dropped.
pub fn command(bin: &Path, dark: bool) -> Command {
    let read = |p: &str| {
        std::fs::read_to_string(p)
            .ok()
            .map(|s| s.trim().to_string())
    };
    let env = |k: &str| std::env::var_os(k).is_some();
    let blocked = userns_blocked(read);
    let mut cmd = Command::new(bin);
    if no_sandbox(
        env("VALERIE_BROWSER_NO_SANDBOX"),
        env("VALERIE_BROWSER_SANDBOX"),
        blocked,
    ) {
        cmd.env("VALERIE_BROWSER_NO_SANDBOX", "1");
    }
    cmd.env("VALERIE_BROWSER_PROFILE", profile())
        .env("VALERIE_BROWSER_DARK", if dark { "1" } else { "0" })
        .env("VALERIE_BROWSER_DMABUF", "0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    cmd
}

/// Cookies and cache: `VALERIE_BROWSER_PROFILE`, else beside the session's file (so a test's
/// `VALERIE_AGENT` world never shares the user's profile, which CEF locks).
fn profile() -> PathBuf {
    if let Some(p) = std::env::var_os("VALERIE_BROWSER_PROFILE") {
        return p.into();
    }
    let session = crate::session::store::path();
    session
        .parent()
        .unwrap_or(Path::new("/tmp"))
        .join("browser")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_binary_is_looked_for_in_order() {
        let places = Places {
            named: None,
            built: Some("/nix/b/valerie-browser".into()),
            beside: Some("/opt/v".into()),
            path: Some("/usr/bin:/bin".into()),
        };
        let only = |want: &'static str| move |p: &Path| p == Path::new(want);
        let find = |want| find_binary(&places, only(want));
        assert_eq!(
            find("/nix/b/valerie-browser"),
            Some("/nix/b/valerie-browser".into())
        );
        assert_eq!(
            find("/opt/v/valerie-browser"),
            Some("/opt/v/valerie-browser".into())
        );
        assert_eq!(
            find("/bin/valerie-browser"),
            Some("/bin/valerie-browser".into())
        );
        assert_eq!(find("/elsewhere"), None);
        let named = Places {
            named: Some("/x".into()),
            ..places.clone()
        };
        assert_eq!(find_binary(&named, only("/nix/b/valerie-browser")), None);
    }

    #[test]
    fn the_sandbox_goes_only_when_blocked_or_asked() {
        let apparmor = |p: &str| p.contains("apparmor").then(|| "1".to_string());
        let blocked = userns_blocked(apparmor);
        assert!(blocked.is_some());
        assert_eq!(userns_blocked(|_| Some("1".into())), blocked);
        assert_eq!(userns_blocked(|_| None), None);
        for (asked, insist, blocked, want) in [
            (false, false, None, false),
            (false, false, Some("x"), true),
            (false, true, Some("x"), false),
            (true, true, None, true),
        ] {
            assert_eq!(
                no_sandbox(asked, insist, blocked),
                want,
                "{asked} {insist} {blocked:?}"
            );
        }
    }
}
