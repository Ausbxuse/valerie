//! Who is calling: the device's name on the tailnet (`tailscale whois`, as valkrie-sync's
//! auth.check), or from this machine the name its `X-Valkrie-Device` header gives (the emulator,
//! a test), else this machine's own name (valkrie-sync's `caller`).

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use axum::http::HeaderMap;

/// How long a looked-up name is believed.
const KEPT: Duration = Duration::from_secs(300);

/// Names looked up, by address, and when.
static NAMES: Mutex<Option<HashMap<IpAddr, (Instant, String)>>> = Mutex::new(None);

/// The device at `ip`; from this machine (its loopback or its own tailnet address: the emulator,
/// a test), the header's name first.
pub async fn name(ip: IpAddr, headers: &HeaderMap) -> String {
    let me = crate::hosts::hostname();
    let device = if ip.is_loopback() {
        me.clone()
    } else {
        tailnet(ip).await
    };
    if device != me {
        return device;
    }
    let said = headers
        .get("x-valkrie-device")
        .and_then(|v| v.to_str().ok());
    said.map(cleaned).filter(|d| !d.is_empty()).unwrap_or(me)
}

/// The tailnet's name for `ip`, looked up once in a while; the address while tailscale doesn't say.
async fn tailnet(ip: IpAddr) -> String {
    if let Some(name) = kept(ip) {
        return name;
    }
    match whois(ip).await {
        Some(name) => {
            let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
            names
                .get_or_insert_default()
                .insert(ip, (Instant::now(), name.clone()));
            name
        }
        // (Tailscale not answering, restarting say, is asked again next time.)
        None => ip.to_string(),
    }
}

fn kept(ip: IpAddr) -> Option<String> {
    let names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    let (at, name) = names.as_ref()?.get(&ip)?;
    (at.elapsed() < KEPT).then(|| name.clone())
}

/// The tailnet's short name for `ip` ("desk.tailnet.example.com." → "desk").
async fn whois(ip: IpAddr) -> Option<String> {
    let out = tokio::process::Command::new("tailscale")
        .args(["whois", "--json", &ip.to_string()])
        .output()
        .await
        .ok()?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let full = v["Node"]["Name"].as_str()?;
    Some(full.split('.').next()?.to_owned()).filter(|n| !n.is_empty())
}

/// Letters, digits and dashes, 40 at most.
fn cleaned(said: &str) -> String {
    let kept = said
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-');
    kept.take(40).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn this_machine_says_who_it_is() {
        let mut headers = HeaderMap::new();
        let here: IpAddr = [127, 0, 0, 1].into();
        assert_eq!(name(here, &headers).await, crate::hosts::hostname());
        headers.insert("x-valkrie-device", "fold8 <emu>".parse().unwrap());
        assert_eq!(name(here, &headers).await, "fold8emu");
    }
}
