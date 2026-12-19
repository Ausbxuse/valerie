//! `GET /file?path=`: a file on this machine, read-only, streamed, for a remote window's viewers
//! and a remote reply's or note's media (iter-864 hub/media.py): a `Range: bytes=` part is
//! answered alone (206), so ffmpeg or a player seeks through a long video without taking it all;
//! a whole file only up to `FILE_MAX`.

use std::io::SeekFrom;
use std::path::{Path, PathBuf};

use axum::extract::Query;
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use valerie_proto::routes::FILE_MAX;

type Refusal = (StatusCode, String);

#[derive(Deserialize)]
pub struct Want {
    path: PathBuf,
}

/// The file's bytes (a range of them when asked), or why not.
pub async fn file(Query(want): Query<Want>, headers: HeaderMap) -> Response {
    match answer(&want.path, headers.get(header::RANGE)).await {
        Ok(answer) => answer,
        Err(refused) => refused.into_response(),
    }
}

async fn answer(path: &Path, range: Option<&HeaderValue>) -> Result<Response, Refusal> {
    let size = size(path)?;
    let file = tokio::fs::File::open(path).await;
    let mut file = file.map_err(|e| (StatusCode::FORBIDDEN, e.to_string()))?;
    let Some(range) = range else {
        if size > FILE_MAX {
            return Err((StatusCode::PAYLOAD_TOO_LARGE, "too large to view".into()));
        }
        let headers = [(header::ACCEPT_RANGES, "bytes".into()), length(size)];
        return Ok((headers, crate::transfer::pieces(file)).into_response());
    };
    let Some((first, last)) = range.to_str().ok().and_then(|r| part(r, size)) else {
        let whole = [(header::CONTENT_RANGE, format!("bytes */{size}"))];
        return Ok((StatusCode::RANGE_NOT_SATISFIABLE, whole).into_response());
    };
    let sought = file.seek(SeekFrom::Start(first)).await;
    sought.map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let headers = [
        (header::ACCEPT_RANGES, "bytes".into()),
        (
            header::CONTENT_RANGE,
            format!("bytes {first}-{last}/{size}"),
        ),
        length(last + 1 - first),
    ];
    let body = crate::transfer::pieces(file.take(last + 1 - first));
    Ok((StatusCode::PARTIAL_CONTENT, headers, body).into_response())
}

fn length(n: u64) -> (HeaderName, String) {
    (header::CONTENT_LENGTH, n.to_string())
}

/// The file's size, refusing a relative path, a missing file and a folder.
fn size(path: &Path) -> Result<u64, Refusal> {
    if !path.is_absolute() {
        return Err((StatusCode::BAD_REQUEST, "not an absolute path".into()));
    }
    let meta =
        std::fs::metadata(path).map_err(|_| (StatusCode::NOT_FOUND, "no such file".into()))?;
    if meta.is_dir() {
        return Err((StatusCode::CONFLICT, "a folder".into()));
    }
    Ok(meta.len())
}

/// One `bytes=` range of a `size`-byte file as its first and last byte (`a-b`, `a-`, the last
/// `-n`); none for anything else, or a range past the end.
fn part(range: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let end = size.checked_sub(1)?;
    let (first, last) = match (first.trim(), last.trim()) {
        ("", n) => (size - n.parse::<u64>().ok()?.min(size), end),
        (a, "") => (a.parse().ok()?, end),
        (a, b) => (a.parse().ok()?, b.parse::<u64>().ok()?.min(end)),
    };
    (first <= last).then_some((first, last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_is_one_part_inside_the_file() {
        assert_eq!(part("bytes=0-", 10), Some((0, 9)));
        assert_eq!(part("bytes=2-4", 10), Some((2, 4)));
        assert_eq!(part("bytes=8-99", 10), Some((8, 9)));
        assert_eq!(part("bytes=-3", 10), Some((7, 9)));
        assert_eq!(part("bytes=-30", 10), Some((0, 9)));
        assert_eq!(part("bytes=-0", 10), None);
        assert_eq!(part("bytes=10-", 10), None);
        assert_eq!(part("bytes=4-2", 10), None);
        assert_eq!(part("bytes=0-1,4-5", 10), None);
        assert_eq!(part("bytes=0-", 0), None);
        assert_eq!(part("items=0-1", 10), None);
    }

    #[test]
    fn refuses_folders_relative_paths_and_missing_files() {
        let dir = std::env::temp_dir().join(format!("valerie-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.png");
        std::fs::write(&f, b"png").unwrap();
        assert_eq!(size(&f).unwrap(), 3);
        assert_eq!(size(&dir).unwrap_err().0, StatusCode::CONFLICT);
        let none = size(&dir.join("none")).unwrap_err().0;
        assert_eq!(none, StatusCode::NOT_FOUND);
        let relative = size("a.png".as_ref()).unwrap_err().0;
        assert_eq!(relative, StatusCode::BAD_REQUEST);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
