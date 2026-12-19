//! A file or a text sent to another device (the phone, a computer) through the hub, which keeps
//! it until the device has it: `valerie send` and the window's "send to the phone" alike. Blocking.

use std::fs::File;
use std::io::{IsTerminal, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::time::Duration;

use sha2::{Digest, Sha256};
use valerie_proto::routes;
use valerie_proto::transfer::{Device, KEPT_DAYS, NewTransfer, Sent, Transfer};

use crate::client;
use crate::files::listing::human_size;

/// Tries in a row that bring nothing before an upload is given up.
const TRIES: u32 = 6;

fn new(to: &str) -> NewTransfer {
    NewTransfer {
        to: to.into(),
        from: crate::term::link::this_machine(),
        ..NewTransfer::default()
    }
}

fn start(new: &NewTransfer) -> Result<Sent, String> {
    let body = serde_json::to_value(new).map_err(|e| e.to_string())?;
    let answer = client::post(routes::TRANSFERS, body)?;
    serde_json::from_str(&answer).map_err(|e| e.to_string())
}

/// Sends the file at `path` to `to`: what happened, in words.
pub fn file(path: &Path, to: &str) -> Result<String, String> {
    let why = |e: std::io::Error| e.to_string();
    let mut file = File::open(path).map_err(why)?;
    let meta = file.metadata().map_err(why)?;
    if !meta.is_file() {
        return Err("a folder: send its files, or an archive of it".into());
    }
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).map_err(why)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let sent = start(&NewTransfer {
        name: name.into_owned(),
        size: meta.len(),
        sha256: hash.finalize().iter().map(|b| format!("{b:02x}")).collect(),
        ..new(to)
    })?;
    upload(&mut file, sent.transfer.clone())?;
    let what = format!("{} ({})", sent.transfer.name, human_size(meta.len()));
    Ok(said(&what, &sent.device))
}

/// Sends `text` (or a link) to `to`: what happened, in words.
pub fn text(text: String, to: &str) -> Result<String, String> {
    let sent = start(&NewTransfer {
        text: Some(text),
        ..new(to)
    })?;
    Ok(said(&format!("\"{}\"", sent.transfer.name), &sent.device))
}

/// The file's bytes to the hub; a broken line or a restarted hub is tried again, from where it got to.
fn upload(file: &mut File, mut t: Transfer) -> Result<(), String> {
    let route = routes::transfer(&t.id);
    let mut tries = 0;
    loop {
        let from = file.seek(SeekFrom::Start(t.received));
        from.map_err(|e| e.to_string())?;
        let rest = Progress {
            file: file.take(t.size - t.received),
            done: t.received,
            size: t.size,
            shown: None,
        };
        let path = format!("{route}?offset={}", t.received);
        let why = match client::put(&path, rest) {
            Ok(_) => return Ok(()),
            Err(why) => why,
        };
        let had = t.received;
        std::thread::sleep(Duration::from_secs(1 << tries.min(4)));
        if let Ok(now) = client::get(&route) {
            t = serde_json::from_str(&now).map_err(|e| e.to_string())?;
            if t.ready {
                return Ok(());
            }
        }
        tries = if t.received > had { 0 } else { tries + 1 };
        if tries == TRIES {
            return Err(why);
        }
    }
}

/// The file being read, its progress on a terminal.
struct Progress<R> {
    file: R,
    done: u64,
    size: u64,
    shown: Option<u64>,
}

impl<R: Read> Read for Progress<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.file.read(buf)?;
        self.done += n as u64;
        let percent = (self.done * 100).checked_div(self.size).unwrap_or(100);
        if self.shown != Some(percent) && std::io::stderr().is_terminal() {
            self.shown = Some(percent);
            let end = if percent == 100 { "\r\x1b[K" } else { "" };
            eprint!("\r{percent}%{end}");
            let _ = std::io::stderr().flush();
        }
        Ok(n)
    }
}

/// "sent fig.pdf (2.0 MB) to Fold8", or why it isn't there yet.
fn said(what: &str, device: &Device) -> String {
    let name = &device.name;
    if device.online {
        return format!("sent {what} to {name}");
    }
    format!(
        "{name} is away (last seen {}): {what} is kept for it and arrives when it is back, within {KEPT_DAYS} days",
        ago(device.last_seen_ms)
    )
}

pub fn ago(ms: u64) -> String {
    let then = chrono::DateTime::from_timestamp_millis(ms as i64).unwrap_or_default();
    match (chrono::Utc::now() - then).num_minutes() {
        ..=0 => "now".into(),
        m @ 1..60 => format!("{m} min ago"),
        m @ 60..1440 => format!("{} h ago", m / 60),
        m => format!("{} d ago", m / 1440),
    }
}
