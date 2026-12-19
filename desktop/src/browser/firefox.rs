//! Firefox's history for the address bar (`[browser] firefox_import`, off by default, as iter-864):
//! the default profile's places.sqlite copied to a temp dir and read there; the profile's own
//! files are only ever copied, never opened.

use std::path::{Path, PathBuf};

use gpui::{App, Context};

use super::places::{Place, Places};

const HISTORY_SQL: &str = "SELECT url, COALESCE(title, ''), CAST(last_visit_date / 1000000 AS INTEGER) \
     FROM moz_places WHERE last_visit_date IS NOT NULL AND hidden = 0 AND url LIKE 'http%' \
     ORDER BY last_visit_date DESC LIMIT 2000";

/// `VALERIE_BROWSER_FIREFOX_IMPORT`, else the config's `[browser] firefox_import`.
pub fn import_on() -> bool {
    if let Ok(v) = std::env::var("VALERIE_BROWSER_FIREFOX_IMPORT") {
        return matches!(v.as_str(), "1" | "true" | "yes" | "on");
    }
    let (_, text) = crate::config::text();
    let doc = text.parse::<toml_edit::DocumentMut>().ok();
    let on = doc
        .as_ref()
        .and_then(|d| d.get("browser")?.get("firefox_import")?.as_bool());
    on.unwrap_or(false)
}

/// The default profile holding a places.sqlite, under `~/.config/mozilla/firefox` (Firefox's
/// XDG home) or `~/.mozilla/firefox`: profiles.ini's install default, else `Default=1`, else
/// the first profile.
pub fn profile(home: &Path) -> Option<PathBuf> {
    let roots = [".config/mozilla/firefox", ".mozilla/firefox"];
    roots.iter().find_map(|r| profile_in(&home.join(r)))
}

fn profile_in(root: &Path) -> Option<PathBuf> {
    let ini = std::fs::read_to_string(root.join("profiles.ini")).ok()?;
    let mut install: Option<String> = None;
    // (path, relative, default)
    let mut profiles: Vec<(String, bool, bool)> = Vec::new();
    let mut section = "";
    for l in ini.lines().map(str::trim) {
        if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s;
            if s.starts_with("Profile") {
                profiles.push((String::new(), true, false));
            }
            continue;
        }
        let Some((k, v)) = l.split_once('=') else {
            continue;
        };
        match (section.starts_with("Install"), profiles.last_mut()) {
            (true, _) if k == "Default" => {
                install.get_or_insert(v.into());
            }
            (false, Some(p)) if section.starts_with("Profile") => match k {
                "Path" => p.0 = v.into(),
                "IsRelative" => p.1 = v != "0",
                "Default" => p.2 = v == "1",
                _ => {}
            },
            _ => {}
        }
    }
    let first = || profiles.iter().find(|p| p.2).or(profiles.first());
    let (path, relative) = match install {
        Some(p) => (p, true),
        None => first().map(|p| (p.0.clone(), p.1))?,
    };
    let dir = if relative {
        root.join(path)
    } else {
        path.into()
    };
    dir.join("places.sqlite").is_file().then_some(dir)
}

/// The profile's history, newest first, read from a copy of places.sqlite (and its -wal) in a
/// temp dir that is removed after. Blocking: run it off the main thread.
pub fn read(profile: &Path) -> Result<Vec<Place>, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let tmp = std::env::temp_dir().join(format!("valerie-places-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let r = read_copy(profile, &tmp);
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

fn read_copy(profile: &Path, tmp: &Path) -> Result<Vec<Place>, String> {
    let db = tmp.join("places.sqlite");
    std::fs::copy(profile.join("places.sqlite"), &db).map_err(|e| format!("copy: {e}"))?;
    let wal = profile.join("places.sqlite-wal");
    if wal.is_file() {
        std::fs::copy(&wal, tmp.join("places.sqlite-wal")).map_err(|e| format!("copy: {e}"))?;
    }
    let conn = rusqlite::Connection::open(&db).map_err(|e| e.to_string())?;
    let mut q = conn.prepare(HISTORY_SQL).map_err(|e| e.to_string())?;
    let rows = q.query_map([], |r| {
        Ok(Place {
            url: r.get(0)?,
            title: r.get(1)?,
            t: r.get(2)?,
        })
    });
    let rows = rows.map_err(|e| e.to_string())?;
    rows.collect::<Result<_, _>>().map_err(|e| e.to_string())
}

/// With the import on, reads Firefox's history once a run (off the main thread); `view` is
/// redrawn when it lands.
pub fn import<V: 'static>(cx: &mut Context<V>) {
    let places = Places::get(cx);
    if places.importing || !import_on() {
        return;
    }
    places.importing = true;
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let Some(profile) = profile(&home) else {
        eprintln!("browser: firefox import: no profile with places.sqlite");
        return;
    };
    let task = cx
        .background_executor()
        .spawn(async move { read(&profile) });
    cx.spawn(async move |view, cx| {
        let pages = task.await;
        let _ = view.update(cx, |_, cx| landed(pages, cx));
    })
    .detach();
}

fn landed(pages: Result<Vec<Place>, String>, cx: &mut App) {
    match pages {
        Ok(p) => Places::get(cx).set_firefox(p),
        Err(e) => eprintln!("browser: firefox import: {e}"),
    }
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_profile_from_profiles_ini() {
        let d = std::env::temp_dir().join(format!("valerie-ff-{}", std::process::id()));
        let ff = d.join(".config/mozilla/firefox");
        for p in ["abc.default", "xyz.other"] {
            std::fs::create_dir_all(ff.join(p)).unwrap();
            std::fs::write(ff.join(p).join("places.sqlite"), b"").unwrap();
        }
        let ini = "[Profile1]\nPath=xyz.other\n\n[Profile0]\nPath=abc.default\nDefault=1\n";
        std::fs::write(ff.join("profiles.ini"), ini).unwrap();
        assert_eq!(profile(&d), Some(ff.join("abc.default")));
        let ini = "[InstallF00]\nDefault=xyz.other\n\n[Profile0]\nPath=abc.default\nDefault=1\n";
        std::fs::write(ff.join("profiles.ini"), ini).unwrap();
        assert_eq!(profile(&d), Some(ff.join("xyz.other")));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A fixture places.sqlite reads back through the copy; the original is not touched.
    #[test]
    fn history_read_from_a_copy() {
        let d = std::env::temp_dir().join(format!("valerie-ffdb-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let db = d.join("places.sqlite");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch(
            "CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, title TEXT, \
             last_visit_date INTEGER, hidden INTEGER DEFAULT 0);\
             INSERT INTO moz_places VALUES(1, 'https://ryanjuckett.com/damped-springs', \
             'Damped Springs', 1764500000000000, 0);\
             INSERT INTO moz_places VALUES(2, 'https://zed.dev/', 'Zed', NULL, 0);\
             INSERT INTO moz_places VALUES(3, 'place:sort=8', NULL, 1764500000000000, 0);",
        )
        .unwrap();
        drop(conn);
        let before = std::fs::metadata(&db).unwrap().modified().unwrap();
        let pages = read(&d).unwrap();
        let url = "https://ryanjuckett.com/damped-springs".to_string();
        let t = 1_764_500_000;
        assert_eq!(
            pages,
            vec![Place {
                url,
                title: "Damped Springs".into(),
                t
            }]
        );
        assert_eq!(std::fs::metadata(&db).unwrap().modified().unwrap(), before);
        let _ = std::fs::remove_dir_all(&d);
    }
}
