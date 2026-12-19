//! A note's `[[wiki]]` links (Obsidian's): rewritten into Markdown links to the note's file so the rich view draws and follows them, and a followed note's file found in its vault.

use std::path::{Path, PathBuf};

/// `md` with each `[[target#heading|shown]]` outside code made `[shown](<dir/target.md>)`.
/// Embeds (`![[…]]`) stay as written, but a picture's (`![[a.png]]`) becomes `![a.png](<dir/a.png>)`.
pub fn linked(md: &str, dir: &Path) -> String {
    let mut out = String::with_capacity(md.len());
    let mut fenced = false;
    for (i, line) in md.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let lead = line.trim_start();
        if lead.starts_with("```") || lead.starts_with("~~~") {
            fenced = !fenced;
        }
        match fenced || !line.contains("[[") {
            true => out.push_str(line),
            false => link_line(line, dir, &mut out),
        }
    }
    out
}

fn link_line(line: &str, dir: &Path, out: &mut String) {
    let mut rest = line;
    let mut code = false;
    while !rest.is_empty() {
        let tick = rest.find('`');
        let open = rest.find("[[").filter(|_| !code);
        match (tick, open) {
            (Some(t), o) if o.is_none_or(|o| t < o) => {
                out.push_str(&rest[..=t]);
                rest = &rest[t + 1..];
                code = !code;
            }
            (_, Some(o)) => {
                let embed = rest[..o].ends_with('!');
                let close = rest[o + 2..].find("]]").map(|c| o + 2 + c);
                let name = |c: usize| rest[o + 2..c].split(['|', '#']).next().unwrap_or("");
                let picture = |c: usize| crate::agents::prose::media::is_picture(name(c));
                match close.filter(|&c| c > o + 2 && (!embed || picture(c))) {
                    Some(c) => {
                        out.push_str(&rest[..o]);
                        out.push_str(&link(&rest[o + 2..c], dir));
                        rest = &rest[c + 2..];
                    }
                    None => {
                        out.push_str(&rest[..o + 2]);
                        rest = &rest[o + 2..];
                    }
                }
            }
            _ => {
                out.push_str(rest);
                rest = "";
            }
        }
    }
}

/// `target#heading|shown` as a Markdown link: the shown text (else the target), to the file.
fn link(inner: &str, dir: &Path) -> String {
    let (target, shown) = inner.split_once('|').unwrap_or((inner, inner));
    let file = target.split('#').next().unwrap_or(target).trim();
    let shown = shown.trim();
    if file.is_empty() {
        return shown.to_string();
    }
    let has_ext = Path::new(file).extension().is_some();
    let name = if has_ext {
        file.into()
    } else {
        format!("{file}.md")
    };
    format!("[{shown}](<{}>)", dir.join(name).display())
}

/// The file a clicked link names (an absolute path or a `file://` URL), else None (a web link).
pub fn file_of(url: &str) -> Option<PathBuf> {
    let path = url.strip_prefix("file://").unwrap_or(url);
    path.starts_with('/').then(|| PathBuf::from(path))
}

/// The file a followed link names: itself when it exists, else the note of that name
/// anywhere in its vault (the nearest folder above holding `.obsidian` or `.git`, else its own).
pub fn resolve(path: &Path) -> PathBuf {
    if path.exists() {
        return path.to_path_buf();
    }
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return path.to_path_buf();
    };
    let root = dir
        .ancestors()
        .find(|d| d.join(".obsidian").exists() || d.join(".git").exists())
        .unwrap_or(dir);
    find(root, name, 6).unwrap_or_else(|| path.to_path_buf())
}

fn find(dir: &Path, name: &std::ffi::OsStr, depth: u8) -> Option<PathBuf> {
    let entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().collect();
    if let Some(hit) = entries.iter().find(|e| e.file_name() == name) {
        return Some(hit.path());
    }
    let sub = entries.iter().filter(|e| {
        !e.file_name().to_string_lossy().starts_with('.') && e.file_type().is_ok_and(|t| t.is_dir())
    });
    sub.filter(|_| depth > 0)
        .find_map(|e| find(&e.path(), name, depth - 1))
}

#[cfg(test)]
mod tests {
    use super::{linked, resolve};
    use std::path::Path;

    #[test]
    fn wiki_links_become_links_to_the_note() {
        let dir = Path::new("/v/notes");
        let cases = [
            ("see [[Home]]", "see [Home](</v/notes/Home.md>)"),
            ("[[Plan#Week|the plan]].", "[the plan](</v/notes/Plan.md>)."),
            (
                "[[a b]] and [[c.pdf]]",
                "[a b](</v/notes/a b.md>) and [c.pdf](</v/notes/c.pdf>)",
            ),
            ("`[[raw]]` [[x]]", "`[[raw]]` [x](</v/notes/x.md>)"),
            ("![[pic.png|300]]", "![300](</v/notes/pic.png>)"),
            ("![[Other note]]", "![[Other note]]"),
            ("[[open", "[[open"),
            ("[[]]", "[[]]"),
            (
                "```\n[[in code]]\n```\n[[y]]",
                "```\n[[in code]]\n```\n[y](</v/notes/y.md>)",
            ),
        ];
        for (md, want) in cases {
            assert_eq!(linked(md, dir), want, "{md}");
        }
    }

    #[test]
    fn a_note_is_found_anywhere_in_its_vault() {
        let v = std::env::temp_dir().join(format!("valerie-wiki-{}", std::process::id()));
        std::fs::create_dir_all(v.join(".git")).unwrap();
        std::fs::create_dir_all(v.join("a/b")).unwrap();
        std::fs::write(v.join("a/b/Deep.md"), "# Deep").unwrap();
        std::fs::write(v.join("Top.md"), "# Top").unwrap();
        let cases = [
            (v.join("Top.md"), v.join("Top.md")),
            (v.join("a/Deep.md"), v.join("a/b/Deep.md")),
            (v.join("a/b/Top.md"), v.join("Top.md")),
            (v.join("a/Missing.md"), v.join("a/Missing.md")),
        ];
        for (asked, want) in cases {
            assert_eq!(resolve(&asked), want, "{asked:?}");
        }
        std::fs::remove_dir_all(&v).unwrap();
    }
}
