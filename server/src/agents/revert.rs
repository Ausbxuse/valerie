//! The review column's hunks against the file on the agent's machine: where a hunk's new text
//! now stands (Enter's line) and putting it back to its old text (`x`/`X`), written atomically.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::{Change, Diff, Hunk};

use crate::vault::file::write_atomic;
use crate::AppState;

type Refusal = (StatusCode, String);

/// `POST /agents/{pid}/revert`: 204, or 409 with the reason the hunk can't go back.
pub async fn revert(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(hunk): Json<Hunk>,
) -> Result<StatusCode, Refusal> {
    known(&state, pid, &hunk)?;
    let done = tokio::task::spawn_blocking(move || revert_file(&hunk.path, &hunk.diff)).await;
    match done {
        Ok(Ok(())) => Ok(StatusCode::NO_CONTENT),
        Ok(Err(why)) => Err((StatusCode::CONFLICT, why)),
        Err(e) => Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

/// `POST /agents/{pid}/line`: the line as text, or 404 when the new text isn't in the file.
pub async fn line(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(hunk): Json<Hunk>,
) -> Result<String, Refusal> {
    known(&state, pid, &hunk)?;
    let text = std::fs::read_to_string(&hunk.path);
    let text = text.map_err(|e| (StatusCode::NOT_FOUND, e.to_string()))?;
    let at = line_in(&text, &hunk.diff);
    at.map(|l| l.to_string()).ok_or((
        StatusCode::NOT_FOUND,
        "its text is no longer in the file".into(),
    ))
}

/// A hunk of an agent this machine runs, on an absolute path.
fn known(state: &AppState, pid: u32, hunk: &Hunk) -> Result<(), Refusal> {
    if !state.sessions.borrow().iter().any(|s| s.pid == pid) {
        return Err((StatusCode::NOT_FOUND, "no such agent".into()));
    }
    if !hunk.path.starts_with('/') {
        return Err((StatusCode::BAD_REQUEST, "an absolute path".into()));
    }
    Ok(())
}

/// The hunk's pieces between gaps: (old lines, new lines, index of the first change in new).
fn pieces(d: &Diff) -> Vec<(Vec<&str>, Vec<&str>, usize)> {
    let mut out = Vec::new();
    for part in d.lines.split(|l| l.change == Change::Gap) {
        let side = |c: Change| part.iter().filter(move |l| l.change != c);
        let old: Vec<&str> = side(Change::Added).map(|l| l.text.as_str()).collect();
        let new: Vec<&str> = side(Change::Removed).map(|l| l.text.as_str()).collect();
        let first = part.iter().take_while(|l| l.change == Change::Same).count();
        if part.iter().any(|l| l.change != Change::Same) {
            out.push((old, new, first));
        }
    }
    out
}

/// Where `needle` first stands in `lines`.
fn find(lines: &[&str], needle: &[&str]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    lines.windows(needle.len()).position(|w| w == needle)
}

/// The 1-based line of the hunk's first change in `text`, if its new text is still there.
pub fn line_in(text: &str, d: &Diff) -> Option<u32> {
    let lines: Vec<&str> = text.lines().collect();
    let (_, new, first) = pieces(d).into_iter().next()?;
    find(&lines, &new).map(|at| (at + first + 1) as u32)
}

/// `text` with the hunk's new text put back to its old text, last piece first. A diff too long to
/// carry whole is refused: undoing the lines it has would leave the rest of the change behind.
pub fn reverted(text: &str, d: &Diff) -> Result<String, String> {
    let count = |c| d.lines.iter().filter(|l| l.change == c).count() as u32;
    if d.added > count(Change::Added) || d.removed > count(Change::Removed) {
        return Err("the edit is too long to revert here".into());
    }
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    for (old, new, _) in pieces(d).into_iter().rev() {
        let have: Vec<&str> = lines.iter().map(String::as_str).collect();
        let at = find(&have, &new).ok_or("its text is no longer in the file")?;
        let old: Vec<String> = old.into_iter().map(String::from).collect();
        lines.splice(at..at + new.len(), old);
    }
    let mut out = lines.join("\n");
    if text.ends_with('\n') && !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

/// Reverts the hunk in the file at `path`, naming what is missing as the old app did.
fn revert_file(path: &str, d: &Diff) -> Result<(), String> {
    let p = std::path::Path::new(path);
    let dir = p
        .parent()
        .map(|d| d.display().to_string())
        .unwrap_or_default();
    if !p.parent().is_some_and(|d| d.is_dir()) {
        return Err(format!("folder {dir} not found"));
    }
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
    let name = name.unwrap_or_default();
    let text = std::fs::read_to_string(p).map_err(|_| format!("{name} not found in {dir}"))?;
    let new = reverted(&text, d)?;
    write_atomic(p, new.as_bytes()).map_err(|e| format!("{name}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use valerie_proto::DiffLine;

    fn diff(lines: &[(Change, &str)]) -> Diff {
        let lines = lines.iter().map(|(change, text)| DiffLine {
            change: *change,
            text: (*text).into(),
        });
        Diff {
            lines: lines.collect(),
            ..Diff::default()
        }
    }

    #[test]
    fn finds_and_reverts_the_new_text() {
        use Change::*;
        let d = diff(&[
            (Same, "a"),
            (Removed, "b"),
            (Added, "B"),
            (Added, "B2"),
            (Same, "c"),
            (Gap, ""),
            (Removed, "y"),
            (Added, "Y"),
        ]);
        let now = "x\na\nB\nB2\nc\nd\nY\n";
        assert_eq!(line_in(now, &d), Some(3));
        assert_eq!(reverted(now, &d).as_deref(), Ok("x\na\nb\nc\nd\ny\n"));
        let cut = Diff {
            added: 9,
            ..d.clone()
        };
        assert!(reverted(now, &cut).is_err(), "only part of it is known");
        assert_eq!(line_in("x\n", &d), None);
        let gone = Err("its text is no longer in the file".to_string());
        assert_eq!(reverted("x\na\nb\nc\nd\ny\n", &d), gone);
    }

    #[test]
    fn a_file_reverts_once_and_names_what_is_missing() {
        let d = diff(&[(Change::Removed, "old"), (Change::Added, "new")]);
        let e = revert_file("/nonexistent-r2/a.rs", &d);
        assert_eq!(e, Err("folder /nonexistent-r2 not found".into()));
        let dir = std::env::temp_dir().join(format!("valerie-revert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.txt");
        std::fs::write(&f, "x\nnew\ny\n").unwrap();
        let path = f.display().to_string();
        assert_eq!(revert_file(&path, &d), Ok(()));
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "x\nold\ny\n");
        assert!(revert_file(&path, &d).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
