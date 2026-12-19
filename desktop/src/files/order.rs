//! The files column's order and what it shows, as the user's `~/.config/yazi/yazi.toml` `[mgr]`
//! says (sort, hidden files, symlinks, linemode), and a folder's rows: hidden files and the `/`
//! filter (the picker's matcher) applied, then sorted.

use std::cmp::Ordering;
use std::path::PathBuf;

use super::listing::Entry;
use crate::picker::rank::Query;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    Natural,
    Alphabetical,
    Mtime,
    Size,
    Extension,
}

/// yazi's `linemode`: the info at the right of each row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linemode {
    None,
    Size,
    Mtime,
    Permissions,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opts {
    pub show_hidden: bool,
    pub sort_by: SortBy,
    pub reverse: bool,
    pub dir_first: bool,
    /// Case-sensitive name order (yazi `sort_sensitive`).
    pub sensitive: bool,
    pub linemode: Linemode,
    /// `name -> target` for symlinks (yazi `show_symlink`).
    pub show_symlink: bool,
}

impl Default for Opts {
    /// yazi's defaults, but natural order (the old app's).
    fn default() -> Self {
        Opts {
            show_hidden: false,
            sort_by: SortBy::Natural,
            reverse: false,
            dir_first: true,
            sensitive: false,
            linemode: Linemode::None,
            show_symlink: true,
        }
    }
}

impl Opts {
    /// The `[mgr]` section of a yazi.toml; anything missing keeps the default.
    pub fn from_yazi_toml(text: &str) -> Opts {
        let mut o = Opts::default();
        let mut in_mgr = false;
        for line in text.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.starts_with('[') {
                in_mgr = line == "[mgr]" || line == "[manager]";
                continue;
            }
            let Some((k, v)) = line.split_once('=').filter(|_| in_mgr) else {
                continue;
            };
            o.set(k.trim(), v.trim().trim_matches('"'));
        }
        o
    }

    fn set(&mut self, key: &str, v: &str) {
        let on = v == "true";
        match key {
            "show_hidden" => self.show_hidden = on,
            "sort_reverse" => self.reverse = on,
            "sort_dir_first" => self.dir_first = on,
            "sort_sensitive" => self.sensitive = on,
            "show_symlink" => self.show_symlink = on,
            "linemode" => {
                self.linemode = match v {
                    "size" => Linemode::Size,
                    "mtime" | "btime" => Linemode::Mtime,
                    "permissions" => Linemode::Permissions,
                    _ => Linemode::None,
                }
            }
            "sort_by" => {
                self.sort_by = match v {
                    "mtime" | "btime" => SortBy::Mtime,
                    "size" => SortBy::Size,
                    "alphabetical" => SortBy::Alphabetical,
                    "extension" => SortBy::Extension,
                    _ => SortBy::Natural,
                }
            }
            _ => {}
        }
    }

    /// `$XDG_CONFIG_HOME/yazi/yazi.toml` (or `~/.config/yazi/yazi.toml`), read-only.
    pub fn load() -> Opts {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        let text = base.and_then(|b| std::fs::read_to_string(b.join("yazi/yazi.toml")).ok());
        text.map(|t| Opts::from_yazi_toml(&t)).unwrap_or_default()
    }
}

/// Natural order: digit runs compare by value ("a2" < "a10"); letters ignore case unless
/// `sensitive`; ties fall back to the bytes so the order is total.
pub fn natural_cmp(a: &str, b: &str, sensitive: bool) -> Ordering {
    let (mut x, mut y) = (a.as_bytes(), b.as_bytes());
    loop {
        let (c, d) = match (x.first(), y.first()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) => (*c, *d),
        };
        let (o, nx, ny) = if c.is_ascii_digit() && d.is_ascii_digit() {
            let nx = x.iter().take_while(|c| c.is_ascii_digit()).count();
            let ny = y.iter().take_while(|c| c.is_ascii_digit()).count();
            (number_cmp(&x[..nx], &y[..ny]), nx, ny)
        } else if sensitive {
            (c.cmp(&d), 1, 1)
        } else {
            (c.to_ascii_lowercase().cmp(&d.to_ascii_lowercase()), 1, 1)
        };
        if o != Ordering::Equal {
            return o;
        }
        (x, y) = (&x[nx..], &y[ny..]);
    }
}

/// Two digit runs by value: leading zeros dropped, then longer is bigger, then lexical.
fn number_cmp(a: &[u8], b: &[u8]) -> Ordering {
    let trim = |s: &[u8]| s.iter().take_while(|&&c| c == b'0').count();
    let (a, b) = (&a[trim(a)..], &b[trim(b)..]);
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

fn ext(name: &str) -> &str {
    match name.rfind('.') {
        Some(0) | None => "",
        Some(i) => &name[i + 1..],
    }
}

/// Indices into `entries` in display order: hidden files and `filter` applied, sorted.
pub fn arrange(entries: &[Entry], opts: &Opts, filter: &str) -> Vec<usize> {
    let mut query = Query::text(filter);
    let mut v: Vec<usize> = (0..entries.len())
        .filter(|&i| opts.show_hidden || !entries[i].hidden())
        .filter(|&i| query.find(&entries[i].name).is_some())
        .collect();
    let name = |a: &Entry, b: &Entry| natural_cmp(&a.name, &b.name, opts.sensitive);
    v.sort_by(|&i, &j| {
        let (a, b) = (&entries[i], &entries[j]);
        if opts.dir_first && a.is_dir != b.is_dir {
            return b.is_dir.cmp(&a.is_dir);
        }
        let o = match opts.sort_by {
            SortBy::Natural => name(a, b),
            SortBy::Alphabetical if opts.sensitive => a.name.cmp(&b.name),
            SortBy::Alphabetical => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            SortBy::Mtime => a.mtime.cmp(&b.mtime).then_with(|| name(a, b)),
            SortBy::Size => a.size.cmp(&b.size).then_with(|| name(a, b)),
            SortBy::Extension => ext(&a.name).cmp(ext(&b.name)).then_with(|| name(a, b)),
        };
        if opts.reverse { o.reverse() } else { o }
    });
    v
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
