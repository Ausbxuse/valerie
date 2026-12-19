//! A note's links read from its text (`[[wiki]]` and Markdown), which note each points at, and the sentence a backlink quotes (iter-864's margins/backlinks.rs).

use std::ops::Range;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Link<'a> {
    /// `[[target|alias]]`: the target.
    Wiki(&'a str),
    /// `[text](url)`: the url.
    Md(&'a str),
    Image,
}

/// The links of a line: (whole range, link, the shown text's range).
pub fn links(s: &str) -> Vec<(Range<usize>, Link<'_>, Range<usize>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        if let Some((len, link, shown)) = wiki(rest).or_else(|| markdown(rest)) {
            out.push((i..i + len, link, (i + shown.start)..(i + shown.end)));
            i += len;
            continue;
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// A `[[wiki]]` link at the start of `rest`: its length, link and shown text's range.
fn wiki(rest: &str) -> Option<(usize, Link<'_>, Range<usize>)> {
    let inner = rest.strip_prefix("[[")?;
    let e = inner.find("]]")?;
    let body = &inner[..e];
    let (target, shown) = match body.find('|') {
        Some(p) => (&body[..p], (2 + p + 1)..(2 + e)),
        None => (body, 2..(2 + body.find('#').unwrap_or(e))),
    };
    Some((e + 4, Link::Wiki(target), shown))
}

/// A Markdown link or image at the start of `rest`, as `wiki`.
fn markdown(rest: &str) -> Option<(usize, Link<'_>, Range<usize>)> {
    let img = rest.starts_with("![");
    if !img && !rest.starts_with('[') {
        return None;
    }
    let o = if img { 2 } else { 1 };
    let c = rest[o..].find("](")? + o;
    if rest[o..c].contains('[') {
        return None;
    }
    let e = rest[c + 2..].find(')')? + c + 2;
    let link = if img {
        Link::Image
    } else {
        Link::Md(&rest[c + 2..e])
    };
    Some((e + 1, link, o..c))
}

/// Text with emphasis and code marks gone.
fn unmarked(out: &mut String, t: &str) {
    let mut j = 0;
    while j < t.len() {
        let r = &t[j..];
        if r.starts_with("**") || r.starts_with("~~") || r.starts_with("__") {
            j += 2;
        } else if r.starts_with('*') || r.starts_with('`') {
            j += 1;
        } else if let Some(c) = r.chars().next() {
            out.push(c);
            j += c.len_utf8();
        }
    }
}

/// A line as read: links as their text, marks gone; the link at `hl` shown as `name`, whose
/// range in the result comes back.
fn plain(s: &str, hl: Range<usize>, name: &str) -> (String, Range<usize>) {
    let mut out = String::new();
    let mut got = 0..0;
    let mut at = 0;
    for (r, link, shown) in links(s) {
        unmarked(&mut out, &s[at..r.start]);
        if r == hl {
            let a = out.len();
            out.push_str(name);
            got = a..out.len();
        } else if link != Link::Image {
            unmarked(&mut out, &s[shown]);
        }
        at = r.end;
    }
    unmarked(&mut out, &s[at..]);
    (out, got)
}

/// The sentence around the link at `r` in `line` (list and quote marks off), the link shown as
/// `name`; and where `name` is in it.
pub fn quote(line: &str, r: Range<usize>, name: &str) -> (String, Range<usize>) {
    const MARKS: [&str; 7] = ["> ", ">", "- [ ] ", "- [x] ", "- ", "* ", "+ "];
    let mut start = line.len() - line.trim_start().len();
    loop {
        let t = &line[start..];
        let skip = MARKS.iter().find(|p| t.starts_with(**p)).map(|p| p.len());
        let skip = skip.or_else(|| {
            let d = t.bytes().take_while(u8::is_ascii_digit).count();
            (d > 0 && t[d..].starts_with(". ")).then_some(d + 2)
        });
        match skip {
            Some(n) if start + n <= r.start => start += n,
            _ => break,
        }
    }
    let shifted = (r.start - start)..(r.end - start);
    let (p, hl) = plain(&line[start..], shifted, name);
    let ends = [". ", "! ", "? "];
    let a = ends.iter().filter_map(|e| p[..hl.start].rfind(e)).max();
    let a = a.map_or(0, |i| i + 2);
    let b = ends.iter().filter_map(|e| p[hl.end..].find(e)).min();
    let b = b.map_or(p.len(), |i| hl.end + i + 1);
    let lead = p[a..b].len() - p[a..b].trim_start().len();
    let off = a + lead;
    let hl = hl.start.saturating_sub(off)..hl.end.saturating_sub(off);
    (p[a..b].trim().to_string(), hl)
}

/// The note's title: its first `# ` heading, else its file name as words.
pub fn title(text: &str, path: &Path) -> String {
    for l in text.lines().take(40) {
        if let Some(t) = l.strip_prefix("# ") {
            return t.replace(['*', '_', '`'], "").trim().to_string();
        }
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    let stem = stem.replace(['-', '_'], " ");
    let mut c = stem.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

/// `p` with `.` and `..` worked out.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

/// Does `link`, in a note in folder `dir`, point at `note`? Both from the vault's root.
pub fn points_at(link: Link, dir: &Path, note: &Path) -> bool {
    let bare = note.with_extension("");
    match link {
        Link::Wiki(t) => {
            let t = t.split(['|', '#']).next().unwrap_or("").trim();
            let t = t.strip_suffix(".md").unwrap_or(t);
            if t.is_empty() {
                false
            } else if t.contains('/') {
                let t = t.trim_start_matches('/');
                normalize(Path::new(t)) == bare || normalize(&dir.join(t)) == bare
            } else {
                let name = bare.file_name().unwrap_or_default().to_string_lossy();
                name.eq_ignore_ascii_case(t)
            }
        }
        Link::Md(u) => {
            let u = u.trim();
            let u = match u.strip_prefix('<').and_then(|u| u.split_once('>')) {
                Some((u, _)) => u,
                None => u.split_whitespace().next().unwrap_or(""),
            };
            let u = u.split('#').next().unwrap_or("");
            if u.is_empty() || u.contains("://") || u.starts_with("mailto:") {
                return false;
            }
            let u = u.replace("%20", " ");
            let p = match u.strip_prefix('/') {
                Some(r) => normalize(Path::new(r)),
                None => normalize(&dir.join(&u)),
            };
            p == note || (p.extension().is_none() && p == bare)
        }
        Link::Image => false,
    }
}
