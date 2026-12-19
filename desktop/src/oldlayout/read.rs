//! The old app's saved windows, read only (the old app may still be running on them):
//! `~/.local/state/valerie/layout.json` (or `VALERIE_OLD_LAYOUT`) and the `nvim-buffers.json`
//! beside it; a tailnet address to its machine's short name by the system's host lookup.

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

/// The old layout file.
pub fn path() -> PathBuf {
    if let Some(p) = std::env::var_os("VALERIE_OLD_LAYOUT").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    home.join(".local/state/valerie/layout.json")
}

/// The layout and the editors' files (Null when missing); None without a readable layout.
pub fn load() -> Option<(Value, Value)> {
    let layout = path();
    let text = std::fs::read_to_string(&layout).ok()?;
    let buffers = std::fs::read_to_string(layout.with_file_name("nvim-buffers.json"));
    let buffers = buffers.ok().and_then(|t| serde_json::from_str(&t).ok());
    Some((
        serde_json::from_str(&text).ok()?,
        buffers.unwrap_or(Value::Null),
    ))
}

/// `192.0.2.8` → `gpu-001`; a name, or an address nothing names, as it is.
pub fn host_name(host: &str) -> String {
    if host.parse::<std::net::IpAddr>().is_err() {
        return host.to_string();
    }
    let out = Command::new("getent").args(["hosts", host]).output();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    let name = text.ok().and_then(|t| {
        let full = t.split_whitespace().nth(1)?.to_string();
        Some(full.split('.').next()?.to_string())
    });
    name.unwrap_or_else(|| host.to_string())
}
