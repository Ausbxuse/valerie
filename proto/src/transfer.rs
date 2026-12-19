//! What one device sends another through the hub (`routes::TRANSFERS`): files, texts and links,
//! kept in the receiving device's inbox until it takes them.

use serde::{Deserialize, Serialize};

/// A device that has asked for its inbox, one of the user's on the tailnet, or the hub itself
/// (`GET /devices`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Device {
    pub name: String,
    /// "android", "linux".
    pub os: String,
    /// It is following its inbox, looked at it in the last few minutes, or is on the tailnet now.
    pub online: bool,
    /// When it was last heard from (Unix ms); 0 if never (known from the tailnet only).
    pub last_seen_ms: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    File,
    Text,
    /// A text that is one web address: opened rather than copied.
    Link,
}

/// `POST /transfers`: a text (or link) whole, or a file about to be uploaded.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct NewTransfer {
    /// A device's name, part of one, or "phone".
    pub to: String,
    /// The sending device's name.
    pub from: String,
    /// The text; without one it is a file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// The file's name and size, and its SHA-256 in hex (the hub works it out when empty).
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub sha256: String,
}

/// Something sent, as the hub holds it.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Transfer {
    pub id: String,
    pub from: String,
    pub to: String,
    pub kind: Kind,
    /// The file's name, or a text's first words.
    pub name: String,
    pub size: u64,
    /// Always set once `ready`.
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub created_ms: u64,
    /// Bytes of the file the hub has: an upload that broke off goes on from here.
    pub received: u64,
    /// All there and checked: in the receiver's inbox.
    pub ready: bool,
}

/// The answer to `POST /transfers`: what the hub made of it, and the device it is for.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Sent {
    pub transfer: Transfer,
    pub device: Device,
}

/// Days the hub keeps what nobody took.
pub const KEPT_DAYS: u64 = 7;
