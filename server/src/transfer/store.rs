//! What is being sent, on disk: one folder per transfer holding `meta.json` and, for a file,
//! `data`, which grows as the upload arrives; its length is how much the hub has.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};
use valerie_proto::transfer::{Kind, NewTransfer, Transfer, KEPT_DAYS};

use crate::vault::file::write_atomic;

pub struct Store(pub PathBuf);

pub fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_millis() as u64
}

impl Store {
    fn dir(&self, id: &str) -> PathBuf {
        self.0.join(id)
    }

    pub fn data(&self, id: &str) -> PathBuf {
        self.dir(id).join("data")
    }

    pub fn get(&self, id: &str) -> Option<Transfer> {
        // An id is a folder's name: never a path out of the store.
        if id.is_empty() || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let text = std::fs::read(self.dir(id).join("meta.json")).ok()?;
        let mut t: Transfer = serde_json::from_slice(&text).ok()?;
        if t.kind == Kind::File {
            t.received = std::fs::metadata(self.data(id)).map_or(0, |m| m.len());
        }
        Some(t)
    }

    pub fn save(&self, t: &Transfer) -> io::Result<()> {
        let json = serde_json::to_vec(t).map_err(io::Error::other)?;
        write_atomic(&self.dir(&t.id).join("meta.json"), &json)
    }

    /// A new transfer to `to`: a text is ready at once, a file once its bytes are here.
    pub fn start(&self, new: NewTransfer, to: String) -> io::Result<Transfer> {
        self.expire();
        let mut t = Transfer {
            id: new_id()?,
            from: new.from,
            to,
            created_ms: now_ms(),
            ..Transfer::default()
        };
        std::fs::create_dir_all(self.dir(&t.id))?;
        match new.text {
            Some(text) => {
                t.kind = kind(&text);
                t.name = first_words(&text);
                t.size = text.len() as u64;
                t.received = t.size;
                t.sha256 = hex(&Sha256::digest(&text));
                t.text = Some(text);
                t.ready = true;
            }
            None => {
                t.name = file_name(&new.name);
                t.size = new.size;
                t.sha256 = new.sha256.to_lowercase();
                std::fs::write(self.data(&t.id), b"")?;
            }
        }
        self.save(&t)?;
        Ok(t)
    }

    /// Every byte is here: checks the file against its hash, or gives it one. A damaged upload
    /// is emptied, to be sent again from the start.
    pub fn finish(&self, mut t: Transfer) -> io::Result<Transfer> {
        let sum = sha256_file(&self.data(&t.id))?;
        if !t.sha256.is_empty() && t.sha256 != sum {
            std::fs::write(self.data(&t.id), b"")?;
            return Err(io::Error::other(format!("{} arrived damaged", t.name)));
        }
        t.sha256 = sum;
        t.ready = true;
        self.save(&t)?;
        Ok(t)
    }

    /// What waits for `device`, oldest first.
    pub fn inbox(&self, device: &str) -> Vec<Transfer> {
        let mut all: Vec<_> = self.all().filter(|t| t.ready && t.to == device).collect();
        all.sort_by_key(|t| t.created_ms);
        all
    }

    pub fn remove(&self, id: &str) -> io::Result<()> {
        std::fs::remove_dir_all(self.dir(id))
    }

    fn all(&self) -> impl Iterator<Item = Transfer> + '_ {
        let dirs = std::fs::read_dir(&self.0).into_iter().flatten().flatten();
        dirs.filter_map(|d| self.get(d.file_name().to_str()?))
    }

    /// Lets go of what nobody took (the sender still has its own).
    fn expire(&self) {
        let kept = Duration::from_secs(KEPT_DAYS * 24 * 3600).as_millis() as u64;
        let old = now_ms().saturating_sub(kept);
        for t in self.all().filter(|t| t.created_ms < old) {
            let _ = self.remove(&t.id);
        }
    }
}

fn new_id() -> io::Result<String> {
    let mut bytes = [0u8; 8];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(hex(&bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The file's SHA-256, read in pieces.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut hash = Sha256::new();
    io::copy(&mut std::fs::File::open(path)?, &mut hash)?;
    Ok(hex(&hash.finalize()))
}

/// A web address alone is a link.
fn kind(text: &str) -> Kind {
    let t = text.trim();
    let web = t.starts_with("http://") || t.starts_with("https://");
    if web && !t.contains(char::is_whitespace) {
        Kind::Link
    } else {
        Kind::Text
    }
}

fn first_words(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty());
    let line = line.unwrap_or_default().trim();
    let cut: String = line.chars().take(60).collect();
    if cut.len() < line.len() || text.trim().lines().count() > 1 {
        cut + "…"
    } else {
        cut
    }
}

/// A sender's file name as one path component that isn't hidden.
fn file_name(name: &str) -> String {
    let last = name.rsplit('/').next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control()).collect();
    let clean = clean.trim().trim_start_matches('.');
    // The longest name a file may have is 255 bytes; room for " (2)" and a temporary's dot.
    let mut from = clean.len().saturating_sub(200);
    while !clean.is_char_boundary(from) {
        from += 1;
    }
    match &clean[from..] {
        "" => "file".to_owned(),
        name => name.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_path_component() {
        for (name, want) in [
            ("a b.pdf", "a b.pdf"),
            ("/etc/passwd", "passwd"),
            ("../../x", "x"),
            ("..", "file"),
            (".hidden", "hidden"),
        ] {
            assert_eq!(file_name(name), want);
        }
        assert!(file_name(&"é".repeat(300)).len() <= 200);
    }

    #[test]
    fn a_web_address_alone_is_a_link() {
        assert_eq!(kind(" https://lucide.dev/icons\n"), Kind::Link);
        assert_eq!(kind("see https://lucide.dev"), Kind::Text);
        assert_eq!(first_words("\nhello\nthere"), "hello…");
        assert_eq!(first_words("hello"), "hello");
    }
}
