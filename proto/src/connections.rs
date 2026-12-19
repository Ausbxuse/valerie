//! Per-machine connections. No peer, network listener or remote build is implicit.
use serde::Deserialize;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Connections {
    pub desktop: Desktop,
    pub server: Server,
    // Developer tooling is optional and only interpreted by scripts/hosts.
    #[serde(rename = "development")]
    _development: serde_json::Map<String, serde_json::Value>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Desktop {
    pub hub: Option<String>,
    pub local: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Server {
    pub listen: Option<SocketAddr>,
    pub clients: Vec<IpAddr>,
    pub workers: Vec<Worker>,
    pub collect: Option<String>,
    pub valkrie: Option<String>,
    pub tailnet: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Worker {
    pub name: String,
    pub url: String,
}

pub fn load() -> Result<Connections, String> {
    let path = std::env::var_os("VALERIE_HOSTS").map(PathBuf::from);
    let explicit = path.is_some();
    let path = if let Some(path) = path {
        path
    } else {
        let root = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|p| p.is_absolute())
                    .map(|p| p.join(".config"))
            });
        let Some(root) = root else {
            return Ok(Connections::default());
        };
        root.join("valerie/hosts.json")
    };
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if !explicit && e.kind() == std::io::ErrorKind::NotFound => {
            Ok(Connections::default())
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Only origins, never credentials, paths or query strings. Server links use HTTP/1 over TCP.
fn origin(value: &mut String, tls: bool) -> Result<(), String> {
    if value.ends_with('/') {
        value.pop();
    }
    let bad = if tls {
        "expected http://host:port or https://host:port"
    } else {
        "expected http://host:port"
    };
    let authority = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://").filter(|_| tls))
        .ok_or(bad)?;
    let (host, port) = authority.rsplit_once(':').ok_or(bad)?;
    if !(valid_name(host)
        || host
            .strip_prefix('[')
            .and_then(|h| h.strip_suffix(']'))
            .is_some_and(|h| h.parse::<std::net::Ipv6Addr>().is_ok()))
        || !port.bytes().all(|b| b.is_ascii_digit())
        || port.parse::<u16>().unwrap_or(0) == 0
    {
        return Err(bad.into());
    }
    Ok(())
}

fn valid_name(name: &str) -> bool {
    name.len() <= 253
        && name.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        })
}

impl Desktop {
    pub fn validate(&mut self) -> Result<(), String> {
        for url in self.hub.iter_mut().chain(&mut self.local) {
            origin(url, true)?;
        }
        if self.local.is_some() && (self.hub.is_none() || self.hub == self.local) {
            return Err("desktop.local requires a distinct desktop.hub".into());
        }
        Ok(())
    }
}

impl Server {
    pub fn validate(&mut self, here: &str) -> Result<SocketAddr, String> {
        let addr = self.listen.unwrap_or_else(|| ([127, 0, 0, 1], 7900).into());
        if addr.ip().is_loopback() {
            if !self.clients.contains(&addr.ip()) {
                self.clients.push(addr.ip());
            }
        } else if self.clients.is_empty() {
            return Err("a network listener requires explicit server.clients or --clients".into());
        }
        let mut names = std::collections::HashSet::new();
        for worker in &mut self.workers {
            if !valid_name(&worker.name)
                || worker.name.eq_ignore_ascii_case(here)
                || !names.insert(worker.name.to_ascii_lowercase())
            {
                return Err("invalid, duplicate or local worker name".into());
            }
            origin(&mut worker.url, false)?;
        }
        for url in self.collect.iter_mut().chain(&mut self.valkrie) {
            origin(url, false)?;
        }
        Ok(addr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_is_private() {
        let mut c: Connections = serde_json::from_str("{}").unwrap();
        assert!(c.desktop.hub.is_none() && c.server.workers.is_empty() && !c.server.tailnet);
        assert!(c.server.validate("desk").unwrap().ip().is_loopback());
        assert_eq!(c.server.clients, [IpAddr::from([127, 0, 0, 1])]);
    }

    #[test]
    fn reject_unsafe_settings() {
        assert!(serde_json::from_str::<Connections>(r#"{"server":{"client":[]}}"#).is_err());
        for url in [
            "http://user@host:80",
            "https://host:80/path",
            "http://host:0",
            "http://-x:1",
            "file:///x",
        ] {
            assert!(origin(&mut url.to_owned(), true).is_err());
        }
        let mut server: Server = serde_json::from_str(r#"{"listen":"0.0.0.0:7900"}"#).unwrap();
        assert!(server.validate("desk").is_err());
        let mut server: Server =
            serde_json::from_str(r#"{"workers":[{"name":"desk","url":"http://[::1]:81"}]}"#)
                .unwrap();
        assert!(server.validate("desk").is_err());
        assert!(server.validate("hub").is_ok());
    }
}
