//! Tests of `attach`: which token opens which menu, the rows offered, and what a pick inserts.

use super::*;
use crate::agents::skills::claude_skills;

#[test]
fn the_token_at_the_caret_opens_its_menu() {
    let t = "Make the settle test cover @spr";
    assert_eq!(token_at(t, t.len()), Some((MenuKind::At, 27, "spr".into())));
    assert_eq!(token_at("mail me@host", 12), None, "an @ inside a word");
    assert_eq!(token_at("@ a", 3), None, "a space closes it");
    assert_eq!(
        token_at("/com", 4),
        Some((MenuKind::Slash, 0, "com".into()))
    );
    assert_eq!(token_at("/", 1), Some((MenuKind::Slash, 0, String::new())));
    assert_eq!(
        token_at("see /com", 8),
        None,
        "a command starts the message"
    );
    assert_eq!(token_at("/compact now", 12), None);
}

#[test]
fn at_lists_files_folders_then_agents() {
    let files: Vec<String> = [
        "crates/motion/src/spring.rs",
        "docs/springs.md",
        "crates/motion/src/lib.rs",
        "README.md",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let agents = vec![Other {
        mention: "@paper".into(),
        name: "paper".into(),
        detail: "hub1 — idle".into(),
    }];
    let rows = at_rows("spr", &files, &agents);
    assert_eq!(rows[0].name, "spring.rs");
    assert_eq!(rows[0].detail, "crates/motion/src");
    assert_eq!(
        rows[0].pick,
        Pick::Insert("@crates/motion/src/spring.rs ".into())
    );
    assert_eq!(rows[1].name, "springs.md");
    assert_eq!(
        rows.last().map(|r| r.name.as_str()),
        Some("paper"),
        "agents always show"
    );
    let motion = at_rows("motion", &files, &[]);
    assert!(
        motion
            .iter()
            .any(|r| r.name == "motion/" && r.detail == "crates — 2 files")
    );
    assert_eq!(
        at_rows("", &files, &agents).last().unwrap().pick,
        Pick::Insert("@paper ".into())
    );
}

#[test]
fn popup_moves_and_tabs_between_groups() {
    let files = vec!["a.rs".to_string(), "b.rs".to_string()];
    let agents = vec![Other {
        mention: "@p".into(),
        name: "p".into(),
        detail: String::new(),
    }];
    let rows = at_rows("", &files, &agents);
    let mut p = Popup {
        kind: MenuKind::At,
        start: 0,
        rows,
        sel: 0,
    };
    p.next_section();
    assert_eq!(p.rows[p.sel].section, "Agents");
    p.next_section();
    assert_eq!(p.sel, 0);
    p.step(-1);
    assert_eq!(p.sel, p.rows.len() - 1);
}

#[test]
fn slash_lists_commands_then_skills() {
    let d = std::env::temp_dir().join(format!("valerie-atmenu-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("skills/writing")).unwrap();
    let skill = "---\nname: writing\ndescription: \"Your preferences. Use whenever.\"\n---\nbody";
    std::fs::write(d.join("skills/writing/SKILL.md"), skill).unwrap();
    std::fs::create_dir_all(d.join("commands")).unwrap();
    std::fs::write(d.join("commands/ship.md"), "Ship the branch\n").unwrap();
    let s = claude_skills(&d, None);
    let names: Vec<&str> = s.iter().map(|s| s.0.as_str()).collect();
    assert_eq!(
        names,
        [
            "code-review",
            "security-review",
            "ship",
            "simplify",
            "writing"
        ]
    );
    assert_eq!(s[4].1, "Your preferences");
    let rows = slash_rows("", &s);
    let first: Vec<&str> = rows.iter().take(7).map(|r| r.name.as_str()).collect();
    assert_eq!(
        first,
        [
            "/compact",
            "/clear",
            "/model",
            "/resume",
            "/logout",
            "/login",
            "/code-review"
        ]
    );
    assert_eq!(rows[0].pick, Pick::Run("/compact".into()));
    assert_eq!(rows[2].pick, Pick::Insert("/model ".into()));
    assert_eq!(rows[5].pick, Pick::Run("/login".into()));
    let log: Vec<String> = slash_rows("log", &[]).into_iter().map(|r| r.name).collect();
    assert_eq!(log, ["/logout", "/login"]);
    assert_eq!(slash_rows("comp", &[])[0].hits, vec![1, 2, 3, 4]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_pick_replaces_the_token() {
    assert_eq!(
        replace("see @spr", 4, 8, "@a/spring.rs "),
        ("see @a/spring.rs ".into(), 17)
    );
    assert_eq!(replace("/com", 0, 4, ""), (String::new(), 0));
}
