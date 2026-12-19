//! Key and modifier codes as CEF takes them: `cef_event_flags_t` bits and Windows virtual keys.

/// CEF's `cef_event_flags_t` bits.
pub mod mods {
    pub const SHIFT: u32 = 1 << 1;
    pub const CONTROL: u32 = 1 << 2;
    pub const ALT: u32 = 1 << 3;
    pub const LEFT_BUTTON: u32 = 1 << 4;
    pub const MIDDLE_BUTTON: u32 = 1 << 5;
    pub const RIGHT_BUTTON: u32 = 1 << 6;
    pub const COMMAND: u32 = 1 << 7;
}

/// The Windows virtual-key code for a GPUI key name (`a`, `enter`, `f5`, `;`
/// …), which is what CEF's off-screen key events are keyed on, on every
/// platform. None for keys a page never sees.
pub fn vk(key: &str) -> Option<i32> {
    let k = key.to_ascii_lowercase();
    let b = k.as_bytes();
    if b.len() == 1 {
        let c = b[0];
        return Some(match c {
            b'a'..=b'z' => (c - b'a' + 0x41) as i32,
            b'0'..=b'9' => c as i32,
            b' ' => 0x20,
            b';' | b':' => 0xBA,
            b'=' | b'+' => 0xBB,
            b',' | b'<' => 0xBC,
            b'-' | b'_' => 0xBD,
            b'.' | b'>' => 0xBE,
            b'/' | b'?' => 0xBF,
            b'`' | b'~' => 0xC0,
            b'[' | b'{' => 0xDB,
            b'\\' | b'|' => 0xDC,
            b']' | b'}' => 0xDD,
            b'\'' | b'"' => 0xDE,
            b'!' => 0x31,
            b'@' => 0x32,
            b'#' => 0x33,
            b'$' => 0x34,
            b'%' => 0x35,
            b'^' => 0x36,
            b'&' => 0x37,
            b'*' => 0x38,
            b'(' => 0x39,
            b')' => 0x30,
            _ => return None,
        });
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<i32>().ok())
        && (1..=24).contains(&n)
    {
        return Some(0x6F + n);
    }
    Some(match k.as_str() {
        "backspace" => 0x08,
        "tab" => 0x09,
        "enter" => 0x0D,
        "shift" => 0x10,
        "control" => 0x11,
        "alt" => 0x12,
        "escape" => 0x1B,
        "space" => 0x20,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "end" => 0x23,
        "home" => 0x24,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "insert" => 0x2D,
        "delete" => 0x2E,
        _ => return None,
    })
}
