//! The viewers' keys as the daily app had them (zathura-like for PDFs, mpv-like for videos): a
//! keystroke in nvim notation, with a count, a `g` prefix or a `/` query, becomes a [`Cmd`].

#[path = "key_parser.rs"]
mod parser;
pub use parser::{KeyParser, Parsed};

#[path = "keys_tests.rs"]
#[cfg(test)]
mod tests;

/// Which key table applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Pdf,
    Image,
    Video,
}

/// A viewer command.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    /// Steps, down positive.
    Scroll(f32),
    /// Steps, right and down positive.
    Pan(f32, f32),
    /// Screens; `d` and `u` are half screens.
    Screen(f32),
    Page(i32),
    /// Page n, 1-based.
    Goto(u32),
    Top,
    Bottom,
    Zoom(f32),
    ZoomFit,
    Rotate,
    /// The query, and whether it searches backward.
    Search(String, bool),
    SearchNext(bool),
    /// Esc: drops the search.
    Clear,
    Reload,
    /// `y`: the selected text to the clipboard.
    Copy,
    /// `H` / `L`: the current page's top or bottom.
    PageTop,
    PageBottom,
    /// `f`: labels on the references in view.
    Hints,
    Enter,
    /// `gd`: to the peeked target.
    PeekJump,
    JumpBack,
    JumpFwd,
    /// `gr`: the reading ruler on or off.
    Ruler,
    /// `Ctrl-r`: the noir recolour on or off.
    Recolor,
    /// `t`: the outline in the picker.
    Toc,
    /// A picked outline entry (0-based).
    Outline(usize),
    /// `ga`: the ruler's line, the selection or the page's text to the window's agent.
    Context,
    /// The picture `n` away in its folder.
    File(i32),
    PlayPause,
    /// Seconds, forward positive.
    Seek(f64),
    SeekStart,
    Volume(f64),
    Mute,
    /// Steps along the speed ladder.
    Speed(i32),
    /// `s`: a video's subtitles shown or hidden.
    Subs,
}

/// Volume step of `9` and `0`, as in mpv.
pub const VOLUME_STEP: f64 = 5.0;

/// A gpui keystroke in nvim notation: `j`, `G`, `<C-d>`, `<Space>`, `<lt>`.
pub fn notation(key: &str, key_char: Option<&str>, ctrl: bool, shift: bool) -> String {
    let named = match key {
        "space" => "Space",
        "enter" => "CR",
        "escape" => "Esc",
        "backspace" => "BS",
        "tab" => "Tab",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "home" => "Home",
        "end" => "End",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        _ if ctrl => return format!("<C-{key}>"),
        _ => {
            return match key_char.filter(|c| !c.is_empty()) {
                Some("<") => "<lt>".into(),
                Some(c) => c.into(),
                None if shift => key.to_uppercase(),
                None => key.into(),
            };
        }
    };
    let prefix = if ctrl {
        "C-"
    } else if shift {
        "S-"
    } else {
        ""
    };
    format!("<{prefix}{named}>")
}

/// `key` in nvim notation, `count` 0 for none, `query` for `/` and `?`.
pub fn command(table: Table, key: &str, count: u32, query: Option<&str>) -> Option<Cmd> {
    match table {
        Table::Pdf => pdf(key, count, query),
        Table::Image => image(key, count),
        Table::Video => video(key, count),
    }
}

fn goto_or(count: u32, none: Cmd) -> Cmd {
    if count > 0 { Cmd::Goto(count) } else { none }
}

fn pdf(key: &str, count: u32, query: Option<&str>) -> Option<Cmd> {
    let n = count.max(1) as f32;
    let cmd = match key {
        "j" | "<Down>" | "<C-e>" => Cmd::Scroll(n),
        "k" | "<Up>" | "<C-y>" => Cmd::Scroll(-n),
        "h" | "<Left>" => Cmd::Pan(-n, 0.0),
        "l" | "<Right>" => Cmd::Pan(n, 0.0),
        "J" => Cmd::Page(n as i32),
        "K" => Cmd::Page(-(n as i32)),
        "<Space>" | "<C-f>" | "<PageDown>" => Cmd::Screen(n),
        "<S-Space>" | "<BS>" | "<C-b>" | "<PageUp>" => Cmd::Screen(-n),
        "d" | "<C-d>" => Cmd::Screen(0.5 * n),
        "u" | "<C-u>" => Cmd::Screen(-0.5 * n),
        "gg" | "<Home>" => goto_or(count, Cmd::Top),
        "G" | "<End>" => goto_or(count, Cmd::Bottom),
        "+" => Cmd::Zoom(1.2f32.powf(n)),
        "-" => Cmd::Zoom(1.2f32.powf(-n)),
        "=" | "0" => Cmd::ZoomFit,
        "r" => Cmd::Rotate,
        "R" => Cmd::Reload,
        "/" | "?" => {
            let q = query.filter(|q| !q.trim().is_empty())?;
            Cmd::Search(q.to_string(), key == "?")
        }
        "n" => Cmd::SearchNext(false),
        "N" => Cmd::SearchNext(true),
        "<Esc>" => Cmd::Clear,
        "y" | "<C-c>" => Cmd::Copy,
        "H" => Cmd::PageTop,
        "L" => Cmd::PageBottom,
        "f" => Cmd::Hints,
        "<CR>" => Cmd::Enter,
        "gd" => Cmd::PeekJump,
        "<C-o>" => Cmd::JumpBack,
        "<C-i>" | "<Tab>" => Cmd::JumpFwd,
        "gr" => Cmd::Ruler,
        "<C-r>" => Cmd::Recolor,
        "ga" => Cmd::Context,
        "t" => Cmd::Toc,
        _ => return None,
    };
    Some(cmd)
}

fn image(key: &str, count: u32) -> Option<Cmd> {
    let n = count.max(1) as f32;
    let cmd = match key {
        "h" | "<Left>" => Cmd::Pan(-n, 0.0),
        "l" | "<Right>" => Cmd::Pan(n, 0.0),
        "j" | "<Down>" => Cmd::Pan(0.0, n),
        "k" | "<Up>" => Cmd::Pan(0.0, -n),
        "+" => Cmd::Zoom(1.25f32.powf(n)),
        "-" => Cmd::Zoom(1.25f32.powf(-n)),
        "=" | "0" => Cmd::ZoomFit,
        "n" | "<Space>" | "J" => Cmd::File(n as i32),
        "p" | "<S-Space>" | "<BS>" | "K" => Cmd::File(-(n as i32)),
        "R" => Cmd::Reload,
        _ => return None,
    };
    Some(cmd)
}

fn video(key: &str, count: u32) -> Option<Cmd> {
    let n = f64::from(count.max(1));
    let cmd = match key {
        "<Space>" | "p" => Cmd::PlayPause,
        "h" | "<Left>" => Cmd::Seek(-5.0 * n),
        "l" | "<Right>" => Cmd::Seek(5.0 * n),
        "j" | "<Down>" => Cmd::Seek(-60.0 * n),
        "k" | "<Up>" => Cmd::Seek(60.0 * n),
        "gg" | "<Home>" => Cmd::SeekStart,
        "9" => Cmd::Volume(-VOLUME_STEP * n),
        "0" => Cmd::Volume(VOLUME_STEP * n),
        "m" => Cmd::Mute,
        "s" => Cmd::Subs,
        "<lt>" => Cmd::Speed(-(n as i32)),
        ">" => Cmd::Speed(n as i32),
        _ => return None,
    };
    Some(cmd)
}
