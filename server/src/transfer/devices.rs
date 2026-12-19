//! The devices things can be sent to: every one that has asked for its inbox, the user's others
//! on the tailnet (what is sent to one waits until it follows its inbox), and the hub itself;
//! those heard are kept in `devices.json` beside the transfers.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use valerie_proto::transfer::Device;

use super::store::now_ms;
use crate::vault::file::write_atomic;

/// A phone asleep looks at its inbox every five minutes; heard within this it is there.
const LOOKS_WITHIN_MS: u64 = 6 * 60 * 1000;

pub struct Devices {
    /// The hub's own name.
    pub me: String,
    file: PathBuf,
    /// Each device's os and when it was last heard, and how many streams it follows now.
    known: Mutex<HashMap<String, (Device, usize)>>,
}

impl Devices {
    pub fn load(me: String, file: PathBuf) -> Devices {
        let saved = std::fs::read(&file).unwrap_or_default();
        let saved: Vec<Device> = serde_json::from_slice(&saved).unwrap_or_default();
        let known = saved.into_iter().map(|d| (d.name.clone(), (d, 0)));
        Devices {
            me,
            file,
            known: Mutex::new(known.collect()),
        }
    }

    /// `name` asked for its inbox (`streams` +1) or its stream ended (-1).
    pub fn heard(&self, name: &str, os: Option<&str>, streams: isize) {
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        let (device, following) = known.entry(name.to_owned()).or_default();
        device.name = name.to_owned();
        if let Some(os) = os {
            device.os = os.to_owned();
        }
        device.last_seen_ms = now_ms();
        *following = following.saturating_add_signed(streams);
        let all: Vec<_> = known.values().map(|(d, _)| d).collect();
        let saved = serde_json::to_vec(&all).map(|json| write_atomic(&self.file, &json));
        if !matches!(saved, Ok(Ok(()))) {
            eprintln!("transfer: {} isn't written", self.file.display());
        }
    }

    /// The hub first, then whoever is there, heard last first. `tailnet`: the user's devices
    /// there ([`super::tailnet::devices`]), each online while the tailnet says so.
    pub fn list(&self, tailnet: &[Device]) -> Vec<Device> {
        let now = now_ms();
        let known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        let there = |(d, following): &(Device, usize)| Device {
            online: *following > 0 || now.saturating_sub(d.last_seen_ms) < LOOKS_WITHIN_MS,
            ..d.clone()
        };
        let mut others: Vec<_> = known.values().map(there).collect();
        for t in tailnet {
            match others.iter_mut().find(|d| d.name == t.name) {
                Some(d) => d.online |= t.online,
                None => others.push(t.clone()),
            }
        }
        others.retain(|d| d.name != self.me);
        others.sort_by_key(|d| (!d.online, std::cmp::Reverse(d.last_seen_ms)));
        let me = Device {
            name: self.me.clone(),
            os: "linux".into(),
            online: true,
            last_seen_ms: now,
        };
        std::iter::once(me).chain(others).collect()
    }

    /// The device `want` names: its whole name, "phone", or a part only one name has.
    pub fn find(&self, want: &str, tailnet: &[Device]) -> Result<Device, String> {
        let all = self.list(tailnet);
        let low = want.trim().to_lowercase();
        if let Some(d) = all.iter().find(|d| d.name.to_lowercase() == low) {
            return Ok(d.clone());
        }
        if low == "phone" {
            let phone = all.iter().find(|d| d.os == "android");
            return phone
                .cloned()
                .ok_or("no phone has opened valerie yet".into());
        }
        let has = |d: &&Device| !low.is_empty() && d.name.to_lowercase().contains(&low);
        let names = |of: Vec<&Device>| {
            let names: Vec<_> = of.iter().map(|d| d.name.as_str()).collect();
            names.join(", ")
        };
        match all.iter().filter(has).collect::<Vec<_>>()[..] {
            [one] => Ok(one.clone()),
            [] => Err(format!(
                "no device called \"{want}\" (there are {})",
                names(all.iter().collect())
            )),
            ref many => Err(format!("\"{want}\" could be {}", names(many.to_vec()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on_tailnet(name: &str, os: &str, online: bool) -> Device {
        Device {
            name: name.into(),
            os: os.into(),
            online,
            last_seen_ms: 0,
        }
    }

    #[test]
    fn the_tailnets_devices_join_those_heard() {
        let dir = std::env::temp_dir().join(format!("valerie-devices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let devices = Devices::load("hub1".into(), dir.join("devices.json"));
        devices.heard("gpu-001", Some("linux"), 1);
        let tailnet = [
            on_tailnet("hub1", "linux", true),
            on_tailnet("gpu-001", "linux", true),
            on_tailnet("desk", "linux", false),
            on_tailnet("fold8", "android", true),
        ];
        let all = devices.list(&tailnet);
        let names: Vec<_> = all.iter().map(|d| (d.name.as_str(), d.online)).collect();
        assert_eq!(
            names,
            [
                ("hub1", true),
                ("gpu-001", true),
                ("fold8", true),
                ("desk", false)
            ]
        );
        // One never heard here is sent to all the same: it waits in its inbox.
        assert_eq!(devices.find("desk", &tailnet).unwrap().name, "desk");
        assert_eq!(devices.find("phone", &tailnet).unwrap().name, "fold8");
        assert!(
            devices.find("desk", &[]).is_err(),
            "not without the tailnet"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
