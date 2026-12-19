//! The command line before any window (iter-864 app/cli.rs): `--help`, the config tools
//! (`--list-actions`, `--check-config`), `valerie setup`, `valerie cd`, `valerie send` and
//! `valerie devices`; anything else opens the app.

mod cd;
mod check;
pub mod launch;
mod send;
mod setup;

pub use setup::launcher;

/// `valerie --help`.
const HELP: &str = "\
valerie [AGENT]              open valerie (at that agent once it is listed)
valerie cd [DIR]             in one of its terminals: make DIR the window's directory (new
                             terminals start there; running shells stay); no DIR: print it
valerie send FILE… | TEXT | -  [--to DEVICE]
                             send files, a text or a link (- is what is piped in) to the
                             phone, or to a computer by its name
valerie devices              what can be sent to, and when each was last seen
valerie setup [--print] | --remove
                             the launcher (desktop entry and icons) for this install
valerie --list-actions | --check-config
";

/// At the start of `main`: a command-line tool does its work and exits; the app goes on.
pub fn run_if_cli() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(status) = run(&args) {
        std::process::exit(status);
    }
}

/// The tool's exit status; `None`: not a tool, open the app.
fn run(args: &[String]) -> Option<i32> {
    let first = args.first()?.as_str();
    let rest = &args[1..];
    match first {
        "--help" | "-h" => {
            print!("{HELP}");
            Some(0)
        }
        "--list-actions" => {
            print!("{}", check::list_actions());
            Some(0)
        }
        "--check-config" => Some(check::run()),
        "setup" => Some(setup::run(rest)),
        "send" => Some(send::run(rest)),
        "devices" if rest.is_empty() => Some(send::devices()),
        "cd" => Some(cd::run(rest)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::run;

    #[test]
    fn an_agent_name_opens_the_app() {
        assert_eq!(run(&[]), None);
        assert_eq!(run(&["valerie-7".into()]), None);
    }
}
