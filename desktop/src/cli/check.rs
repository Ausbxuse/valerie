//! `valerie --check-config` (the file parses; each `[keys]` line names a chord and an action the
//! app knows) and `valerie --list-actions` (every action `[keys]` can bind, with its defaults).

use std::fmt::Write;

use crate::keys::{bind, table};

/// The actions as `[keys]` names them, their default chords and their panel section.
pub fn list_actions() -> String {
    let mut out = String::new();
    for b in table::BINDINGS {
        let chords = if b.chords.is_empty() {
            "-".to_owned()
        } else {
            b.chords.join(", ")
        };
        let _ = writeln!(out, "{:<24} {:<22} {}", b.name, chords, b.section);
    }
    out
}

/// What is wrong in `text`: a syntax error (fatal), or `[keys]` lines the app skips.
pub fn problems(text: &str) -> Result<Vec<String>, String> {
    text.parse::<toml_edit::DocumentMut>()
        .map_err(|e| e.to_string().trim_end().to_owned())?;
    let mut out = Vec::new();
    for (lhs, rhs) in bind::keys_table(text) {
        if bind::parse(&lhs).is_none() {
            out.push(format!("[keys] \"{lhs}\": not a chord"));
        } else if !matches!(rhs.as_str(), "none" | "unbind" | "") && table::named(&rhs).is_none() {
            out.push(format!(
                "[keys] \"{lhs}\" = \"{rhs}\": no such action (valerie --list-actions)"
            ));
        }
    }
    Ok(out)
}

/// Checks the user's file; 1 when it doesn't parse, 0 otherwise (skipped lines are warnings).
pub fn run() -> i32 {
    let hosts = valerie_proto::connections::load().and_then(|mut config| {
        config.desktop.validate()?;
        config.server.validate(&crate::term::link::this_machine())
    });
    if let Err(e) = hosts {
        eprintln!("valerie: connection settings: {e}");
        return 1;
    }
    let Some(path) = crate::config::path() else {
        println!("no config path (HOME unset)");
        return 1;
    };
    let shown = path.display();
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("{shown}: none (the defaults apply)");
            return 0;
        }
        Err(e) => {
            println!("{shown}: {e}");
            return 1;
        }
    };
    match problems(&text) {
        Err(e) => {
            println!("{shown}: {e}");
            1
        }
        Ok(warnings) if warnings.is_empty() => {
            println!("{shown}: ok");
            0
        }
        Ok(warnings) => {
            for w in warnings {
                println!("{shown}: {w} (warning: skipped)");
            }
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::problems;

    #[test]
    fn the_file_is_judged_as_the_app_reads_it() {
        assert_eq!(
            problems("theme = \"dark\"\n[keys]\n\"alt+d\" = \"shell.toggle\"\n"),
            Ok(vec![])
        );
        assert_eq!(problems("[keys]\n\"alt+d\" = \"none\"\n"), Ok(vec![]));
        let bad = problems("[keys]\n\"alt+d\" = \"shell.togle\"\n").unwrap();
        assert!(bad[0].contains("no such action"), "{bad:?}");
        let chord = problems("[keys]\n\"alt+\u{e9}\u{e9}\" = \"shell.toggle\"\n").unwrap();
        assert!(chord[0].contains("not a chord"), "{chord:?}");
        assert!(problems("[keys\n").unwrap_err().contains("line 1"));
    }

    #[test]
    fn every_action_is_listed() {
        let list = super::list_actions();
        assert!(list.contains("shell.toggle") && list.contains("alt+d"));
        let update = list.lines().find(|l| l.starts_with("app.update ")).unwrap();
        assert_eq!(
            update.split_whitespace().collect::<Vec<_>>(),
            ["app.update", "-", "App"]
        );
    }
}
