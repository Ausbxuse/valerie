//! The link index on a temporary vault shaped as the demo's (Garden ↔ Seeds ↔ Home).

use std::path::{Path, PathBuf};

use super::index::Index;
use super::links::quote;

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Temp {
        let dir = std::env::temp_dir().join(format!("valerie-links-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("notes")).unwrap();
        let write = |p: &str, t: &str| std::fs::write(dir.join(p), t).unwrap();
        write("Home.md", "## Todo\n- [ ] Tea\n");
        write(
            "Garden.md",
            "# Garden plan\n\nThe week is on [[Home]]; what to sow is in [[Seeds|the seed list]].\n",
        );
        write("Seeds.md", "# Seeds\n\n- [ ] Peas\n\nBack to [[Garden]].\n");
        write(
            "notes/Beds.md",
            "# Beds\n\n```\n[[Garden]]\n```\nSee [the plan](../Garden.md#beds).\n",
        );
        Temp(dir)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn names(index: &Index, asked: &str) -> Vec<(String, usize, String)> {
    let mut got: Vec<_> = index
        .backlinks(asked)
        .links
        .into_iter()
        .map(|b| (b.path, b.line, b.quote))
        .collect();
    got.sort();
    got
}

#[test]
fn each_note_lists_the_notes_linking_to_it() {
    let v = Temp::new("list");
    let index = Index::new(v.0.clone());
    index.refresh_dir(Path::new(""));
    let garden = names(&index, "Garden.md");
    assert_eq!(
        garden,
        [
            ("Seeds.md".into(), 5, "Back to Garden plan.".into()),
            ("notes/Beds.md".into(), 6, "See Garden plan.".into()),
        ]
    );
    let seeds = index.backlinks(&v.0.join("Seeds.md").to_string_lossy());
    assert_eq!(seeds.note, "Seeds.md");
    let [one] = &seeds.links[..] else {
        panic!("{seeds:?}")
    };
    assert_eq!(
        (one.path.as_str(), one.name.as_str()),
        ("Garden.md", "Garden plan")
    );
    assert_eq!(&one.quote[one.hl.0..one.hl.1], "Seeds");
    assert_eq!(names(&index, "Home.md")[0].0, "Garden.md");
    // Another machine's copy of the vault: found by its tail.
    let far = names(&index, "/home/someone/Valkrie/notes/../Seeds.md");
    assert_eq!(far.len(), 1);
    assert!(names(&index, "/elsewhere/Missing.md").is_empty());
}

#[test]
fn a_written_or_removed_note_changes_the_list() {
    let v = Temp::new("change");
    let index = Index::new(v.0.clone());
    index.refresh_dir(Path::new(""));
    std::fs::write(v.0.join("Seeds.md"), "# Seeds\n\nNo links now.\n").unwrap();
    index.refresh(Path::new("Seeds.md"));
    assert_eq!(names(&index, "Garden.md").len(), 1);
    std::fs::remove_dir_all(v.0.join("notes")).unwrap();
    index.refresh_dir(Path::new("notes"));
    assert!(names(&index, "Garden.md").is_empty());
}

#[test]
fn a_quote_is_the_sentence_around_the_link() {
    let line = "- [ ] First one. Then [[Seeds|seeds]] go in! Last.";
    let r = line.find("[[").unwrap()..line.find("]]").unwrap() + 2;
    let (q, hl) = quote(line, r, "Seeds");
    assert_eq!(q, "Then Seeds go in!");
    assert_eq!(&q[hl], "Seeds");
}
