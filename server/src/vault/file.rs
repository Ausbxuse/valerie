//! Home.md on disk: its lines as the column draws them, and a change written to it. Before
//! each write the old text is kept in the history; a removed line goes to the vault's
//! `.trash`, and Home.times notes what was written and ticked.

use std::io::{self, Write};
use std::path::Path;

use valerie_proto::vault::{LineKind, TodoLine, TodoOp};

use super::model::{self, Change, Refused};
use super::times::{self, Times};
use super::{history, words, HOME, TIMES};

/// Where removed lines are kept, one `when<TAB>line` each.
const REMOVED: &str = "Home.md removed lines.txt";

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Home.md's lines now.
pub fn lines(root: &Path) -> Vec<TodoLine> {
    let times = times::read(&read(&root.join(TIMES)));
    let text = read(&root.join(HOME));
    model::split(&text)
        .iter()
        .map(|raw| line(raw, &times))
        .collect()
}

fn line(raw: &str, times: &Times) -> TodoLine {
    let kind = words::kind(raw);
    let text = match words::heading(raw) {
        Some((_, title)) if kind == LineKind::Heading => title.to_string(),
        _ => words::key(raw),
    };
    TodoLine {
        raw: raw.to_string(),
        kind,
        depth: words::depth(raw),
        text,
        done: words::task(raw),
        done_on: times.done_on(raw),
    }
}

/// Makes `op` on Home.md as it is now; the change that undoes it. The caller holds the
/// vault's lock.
pub fn apply(root: &Path, op: &TodoOp) -> io::Result<Result<TodoOp, Refused>> {
    let path = root.join(HOME);
    let old = std::fs::read(&path).unwrap_or_default();
    let lines = model::split(&String::from_utf8_lossy(&old));
    let applied = match model::apply(&lines, op) {
        Ok(a) => a,
        Err(refused) => return Ok(Err(refused)),
    };
    if applied.change == Change::None {
        return Ok(Ok(applied.undo));
    }
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    if !old.is_empty() {
        history::keep(root, &old)?;
    }
    if let Change::Removed(line) = &applied.change {
        append(&root.join(".trash"), REMOVED, &format!("{now}\t{line}\n"))?;
    }
    // Home.times first: the line's new state is read with its tick.
    let entries = times::read(&read(&root.join(TIMES))).entries(&applied.change, &now);
    if !entries.is_empty() {
        append(root, TIMES, &entries)?;
    }
    write_atomic(&path, model::join(&applied.lines).as_bytes())?;
    Ok(Ok(applied.undo))
}

/// Puts kept version `name` back as Home.md, keeping the current text first.
pub fn restore(root: &Path, name: &str) -> io::Result<()> {
    let text = history::version(root, name)?;
    let path = root.join(HOME);
    let old = std::fs::read(&path).unwrap_or_default();
    if old == text {
        return Ok(());
    }
    if !old.is_empty() {
        history::keep(root, &old)?;
    }
    write_atomic(&path, &text)
}

fn append(dir: &Path, name: &str, text: &str) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(name))?;
    f.write_all(text.as_bytes())
}

/// Moves a file within the vault (into the trash, or back).
pub fn move_to(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::rename(from, to)
}

/// Writes through a hidden file beside `path` and a rename, so no reader (the phone's sync,
/// Syncthing) sees half a file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.valerie-tmp"));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}
