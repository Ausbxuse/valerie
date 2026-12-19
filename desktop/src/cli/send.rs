//! `valerie send FILE… | TEXT | - [--to DEVICE]` and `valerie devices`: files, texts and links to
//! the phone or another computer through the hub (`to_device`), which keeps them until the
//! device has them.

use std::io::Read;
use std::path::Path;

use valerie_proto::routes;
use valerie_proto::transfer::Device;

use crate::{client, to_device};

const USAGE: &str = "usage: valerie send FILE… | TEXT | -  [--to DEVICE]";

/// What the arguments ask to send, and to whom.
#[derive(Debug, PartialEq)]
enum What {
    Files(Vec<String>),
    Text(String),
    Stdin,
}

/// `valerie send`; its exit status.
pub fn run(args: &[String]) -> i32 {
    match asked(args, &|p| Path::new(p).exists()).and_then(|(what, to)| send(what, &to)) {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("valerie send: {why}");
            1
        }
    }
}

fn asked(args: &[String], exists: &dyn Fn(&str) -> bool) -> Result<(What, String), String> {
    let mut to = "phone".to_owned();
    let mut words = Vec::new();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--to" => to = args.next().ok_or(USAGE)?.clone(),
            "--help" | "-h" => return Err(USAGE.into()),
            _ => words.push(arg.clone()),
        }
    }
    let files = words.iter().filter(|w| exists(w)).count();
    let what = match &words[..] {
        [] => return Err(USAGE.into()),
        [one] if one == "-" => What::Stdin,
        _ if files == words.len() => What::Files(words),
        // A file among files that isn't there, or a lone word shaped like one: a slip, not a text.
        _ => match words
            .iter()
            .find(|w| !exists(w) && (files > 0 || like_a_file(w)))
        {
            Some(missing) if files > 0 || words.len() == 1 => {
                return Err(format!("there is no file {missing}"));
            }
            _ => What::Text(words.join(" ")),
        },
    };
    Ok((what, to))
}

/// "notes/a.md" or "fig.pdf", not a sentence or a web address.
fn like_a_file(word: &str) -> bool {
    let ext = word.rsplit_once('.').map_or("", |(_, ext)| ext);
    let has_ext = (1..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric());
    !word.contains(char::is_whitespace) && !word.contains("://") && (word.contains('/') || has_ext)
}

fn send(what: What, to: &str) -> Result<(), String> {
    let text = match what {
        What::Files(paths) => {
            for path in paths {
                let sent = to_device::file(Path::new(&path), to);
                println!("{}", sent.map_err(|e| format!("{path}: {e}"))?);
            }
            return Ok(());
        }
        What::Text(text) => text,
        What::Stdin => {
            let mut text = String::new();
            let read = std::io::stdin().read_to_string(&mut text);
            read.map_err(|_| "the input isn't text: save it in a file and send that")?;
            text
        }
    };
    if text.trim().is_empty() {
        return Err("nothing to send".into());
    }
    println!("{}", to_device::text(text, to)?);
    Ok(())
}

/// `valerie devices`; its exit status.
pub fn devices() -> i32 {
    let all = client::get(routes::DEVICES)
        .and_then(|a| serde_json::from_str::<Vec<Device>>(&a).map_err(|e| e.to_string()));
    match all {
        Ok(all) => {
            for d in all {
                let there = match (d.online, d.last_seen_ms) {
                    (true, _) => "online".into(),
                    // (Known from the tailnet only: never heard here.)
                    (false, 0) => "offline".into(),
                    (false, ms) => format!("last seen {}", to_device::ago(ms)),
                };
                println!("{:<20} {:<8} {there}", d.name, d.os);
            }
            0
        }
        Err(why) => {
            eprintln!("valerie devices: {why}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(args: &[&str]) -> Result<(What, String), String> {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        asked(&args, &|p| p.ends_with(".there"))
    }

    #[test]
    fn files_text_or_stdin() {
        let files = |f: &[&str]| What::Files(f.iter().map(|f| f.to_string()).collect());
        let phone = |what| Ok((what, "phone".to_owned()));
        assert_eq!(
            ask(&["a.there", "b.there"]),
            phone(files(&["a.there", "b.there"]))
        );
        assert_eq!(ask(&["-"]), phone(What::Stdin));
        assert_eq!(ask(&["buy", "milk"]), phone(What::Text("buy milk".into())));
        let link = "https://lucide.dev/a.svg";
        assert_eq!(ask(&[link]), phone(What::Text(link.into())));
        assert_eq!(ask(&["see a.txt"]), phone(What::Text("see a.txt".into())));
        assert_eq!(
            ask(&["--to", "desk", "a.there"]),
            Ok((files(&["a.there"]), "desk".into()))
        );
        assert!(ask(&["report.pdf"]).is_err(), "a mistyped file");
        assert!(ask(&["a.there", "b.txt"]).is_err(), "one of two is missing");
        assert!(ask(&[]).is_err());
    }
}
