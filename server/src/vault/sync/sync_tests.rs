//! Table-ish tests of a sync round against a vault in a temp folder: one- and two-sided edits,
//! merges, conflict copies, removals into the trash, pictures, rounds and refused paths.

use std::fs;
use std::path::PathBuf;

use base64::Engine;
use valerie_proto::sync::{ClientFile, SyncRequest};

use super::paths::hash;
use super::store::write;
use super::{sync, RESPONSE_BUDGET};

fn vault(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("valerie-sync-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    root
}

fn up(path: &str, base: Option<&str>, text: Option<&str>) -> ClientFile {
    let local = text.map(|t| hash(t.as_bytes()));
    let changed = local.as_deref() != base;
    ClientFile {
        path: path.into(),
        base: base.map(String::from),
        local,
        content: if changed {
            text.map(String::from)
        } else {
            None
        },
        ..Default::default()
    }
}

fn req(files: Vec<ClientFile>) -> SyncRequest {
    SyncRequest {
        device: None,
        files,
    }
}

#[test]
fn round_trip_and_two_sided_home_merge() {
    let root = vault("rt");
    let blank = "## Todo\n\n## Thoughts\n\n";
    let phone = blank.replace("## Thoughts\n", "## Thoughts\n- 09:00 phone\n");
    let files = vec![
        up("Home.md", None, Some(&phone)),
        up("Notes/A.md", None, Some("a\n")),
    ];
    let r = sync(&root, "phone", req(files)).unwrap();
    assert_eq!((r.received, r.changes.len()), (2, 0));
    let base = r.bases["Home.md"].clone().unwrap();
    let desk = phone.replace("## Todo\n", "## Todo\n- [ ] desk todo\n");
    write(&root.join("Home.md"), desk.as_bytes()).unwrap();
    let phone2 = phone.replace("## Thoughts\n", "## Thoughts\n- 11:00 phone again\n");
    let r = sync(
        &root,
        "phone",
        req(vec![up("Home.md", Some(&base), Some(&phone2))]),
    )
    .unwrap();
    let merged = r.changes.iter().find(|c| c.path == "Home.md").unwrap();
    let merged = merged.content.clone().unwrap();
    for want in ["- [ ] desk todo", "- 11:00 phone again", "- 09:00 phone"] {
        assert!(merged.contains(want), "{want} missing from:\n{merged}");
    }
    // Not listed this time: the device gets it as new.
    assert!(r.changes.iter().any(|c| c.path == "Notes/A.md"));
    assert_eq!(fs::read_to_string(root.join("Home.md")).unwrap(), merged);
    // The replaced Home.md is in its history.
    assert_eq!(
        fs::read_dir(root.join(".valkrie/history/Home.md"))
            .unwrap()
            .count(),
        1
    );
    fs::remove_dir_all(&root).ok();
}

#[test]
fn both_sides_made_home_merge_from_the_blank_one() {
    let root = vault("blank");
    let blank = "## Todo\n\n## Thoughts\n\n";
    write(
        &root.join("Home.md"),
        blank
            .replace("## Todo\n", "## Todo\n- [ ] desk\n")
            .as_bytes(),
    )
    .unwrap();
    let phone = blank.replace("## Todo\n", "## Todo\n- [ ] phone\n");
    let r = sync(&root, "phone", req(vec![up("Home.md", None, Some(&phone))])).unwrap();
    let m = r.changes[0].content.clone().unwrap();
    assert!(m.contains("- [ ] desk") && m.contains("- [ ] phone"), "{m}");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_conflicting_rewrite_makes_a_copy_and_a_removal_loses_to_an_edit() {
    let root = vault("cf");
    let r = sync(
        &root,
        "phone",
        req(vec![up("Notes/B.md", None, Some("x\ny\n"))]),
    )
    .unwrap();
    let base = r.bases["Notes/B.md"].clone().unwrap();
    write(&root.join("Notes/B.md"), b"x\nserver\n").unwrap();
    let r = sync(
        &root,
        "fold8",
        req(vec![up("Notes/B.md", Some(&base), Some("x\nphone\n"))]),
    )
    .unwrap();
    assert_eq!(r.conflicts.len(), 1, "{r:?}");
    assert!(r.conflicts[0].starts_with("Notes/B (conflict fold8 "));
    let server = Some("x\nserver\n");
    assert!(r
        .changes
        .iter()
        .any(|c| c.path == "Notes/B.md" && c.content.as_deref() == server));
    assert!(r.changes.iter().any(|c| c.path == r.conflicts[0]));
    let sb = r.bases["Notes/B.md"].clone().unwrap();
    write(&root.join("Notes/B.md"), b"x\nserver 2\n").unwrap();
    let r = sync(&root, "phone", req(vec![up("Notes/B.md", Some(&sb), None)])).unwrap();
    let kept = Some("x\nserver 2\n");
    assert!(r
        .changes
        .iter()
        .any(|c| c.path == "Notes/B.md" && c.content.as_deref() == kept));
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_removal_goes_to_the_trash() {
    let root = vault("rm");
    write(&root.join("Notes/C.md"), b"c\n").unwrap();
    let base = hash(b"c\n");
    let r = sync(
        &root,
        "phone",
        req(vec![up("Notes/C.md", Some(&base), None)]),
    )
    .unwrap();
    assert_eq!(r.bases["Notes/C.md"], None);
    assert!(!root.join("Notes/C.md").exists());
    assert_eq!(fs::read_to_string(root.join(".trash/C.md")).unwrap(), "c\n");
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_path_it_mustnt_write_is_passed_over() {
    let root = vault("pass");
    let outside = vault("pass-outside");
    std::os::unix::fs::symlink(&outside, root.join("Linked")).unwrap();
    let files = vec![
        up("../x.md", None, Some("x")),
        up("Linked/y.md", None, Some("y\n")),
        up("Notes/A.md", None, Some("a\n")),
    ];
    let r = sync(&root, "phone", req(files)).unwrap();
    assert_eq!(r.bases.keys().collect::<Vec<_>>(), ["Notes/A.md"]);
    assert!(!outside.join("y.md").exists() && !root.parent().unwrap().join("x.md").exists());
    fs::remove_dir_all(&root).ok();
    fs::remove_dir_all(&outside).ok();
}

#[test]
fn pictures_travel_as_base64_and_big_downloads_are_batched() {
    let root = vault("img");
    let png = vec![0x89u8, b'P', b'N', b'G', 0, 255, 1];
    let f = ClientFile {
        path: "Attachments/a.png".into(),
        local: Some(hash(&png)),
        content: Some(base64::engine::general_purpose::STANDARD.encode(&png)),
        b64: true,
        ..Default::default()
    };
    let later = ClientFile {
        path: "Attachments/later.png".into(),
        local: Some("ff".into()),
        deferred: true,
        ..Default::default()
    };
    let r = sync(&root, "phone", req(vec![f, later])).unwrap();
    assert_eq!(fs::read(root.join("Attachments/a.png")).unwrap(), png);
    assert!(r.more && r.bases["Attachments/later.png"].is_none());
    for n in 0..3u8 {
        write(
            &root.join(format!("Attachments/big{n}.jpg")),
            &vec![n; 7 << 20],
        )
        .unwrap();
    }
    let r = sync(&root, "laptop", req(vec![])).unwrap();
    let got = r.changes.iter().filter(|c| c.path.contains("big")).count();
    assert!(r.more && got == 2, "{got}");
    let had = r.bases.iter().filter_map(|(p, b)| {
        let b = b.clone()?;
        let (base, local) = (Some(b.clone()), Some(b));
        Some(ClientFile {
            path: p.clone(),
            base,
            local,
            ..Default::default()
        })
    });
    let r = sync(&root, "laptop", req(had.collect())).unwrap();
    assert!(!r.more && r.changes.iter().filter(|c| c.path.contains("big")).count() == 1);
    fs::remove_dir_all(&root).ok();
}

#[test]
fn a_merge_is_never_held_back_and_a_gutted_note_is_kept() {
    let root = vault("held");
    let r = sync(
        &root,
        "phone",
        req(vec![up("Home.md", None, Some("a\nb\nc\n"))]),
    )
    .unwrap();
    let base = r.bases["Home.md"].clone().unwrap();
    write(&root.join("Home.md"), b"a\nb\nC\n").unwrap();
    write(
        &root.join("Attachments/big.jpg"),
        &vec![1u8; RESPONSE_BUDGET + 1],
    )
    .unwrap();
    let r = sync(
        &root,
        "phone",
        req(vec![up("Home.md", Some(&base), Some("a\nB\nc\n"))]),
    )
    .unwrap();
    let merged = r
        .changes
        .iter()
        .find(|c| c.path == "Home.md")
        .and_then(|c| c.content.clone());
    assert_eq!(merged.as_deref(), Some("a\nB\nC\n"));
    assert!(r.conflicts.is_empty());
    let note: String = (0..40)
        .map(|i| format!("- [ ] todo number {i}\n"))
        .collect();
    write(&root.join("Notes/N.md"), note.as_bytes()).unwrap();
    let nb = hash(note.as_bytes());
    let r = sync(
        &root,
        "phone",
        req(vec![up("Notes/N.md", Some(&nb), Some(""))]),
    )
    .unwrap();
    assert_eq!(fs::read_to_string(root.join("Notes/N.md")).unwrap(), note);
    assert_eq!(r.conflicts.len(), 1);
    fs::remove_dir_all(&root).ok();
}
