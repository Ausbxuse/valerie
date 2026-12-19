//! Tests of `plan`: when a shim falls back to the real program, what it asks the app, and the answers.

use super::*;

fn env() -> Env {
    Env {
        sock: true,
        session: Some("term-1".into()),
        ttys: true,
        ..Env::default()
    }
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn falls_back_without_the_app_or_a_terminal() {
    let cwd = Path::new("/w");
    let cases: [(&str, Env); 5] = [
        (
            "no socket",
            Env {
                sock: false,
                ..env()
            },
        ),
        ("ssh", Env { ssh: true, ..env() }),
        (
            "inside nvim",
            Env {
                in_nvim: true,
                ..env()
            },
        ),
        (
            "piped",
            Env {
                ttys: false,
                ..env()
            },
        ),
        (
            "no session",
            Env {
                session: None,
                ..env()
            },
        ),
    ];
    for (why, e) in cases {
        assert_eq!(plan("yazi", &[], cwd, &e), Plan::Real, "{why}");
    }
}

#[test]
fn unknown_flags_run_the_real_program() {
    let cwd = Path::new("/w");
    for (prog, a) in [
        ("yazi", vec!["--chooser-file", "/x"]),
        ("yazi", vec!["-V"]),
        ("yazi", vec!["a", "b"]),
        ("yazi", vec!["--cwd-file"]),
        ("nvim", vec!["--headless"]),
        ("nvim", vec!["-c", "q", "a"]),
        ("vim", vec!["+/word", "a"]),
    ] {
        assert_eq!(
            plan(prog, &args(&a), cwd, &env()),
            Plan::Real,
            "{prog} {a:?}"
        );
    }
}

#[test]
fn yazi_asks_with_its_folder_and_cwd_file() {
    let a = args(&["--cwd-file=/tmp/f", "src"]);
    let Plan::Ask(req, file) = plan("yazi", &a, Path::new("/w"), &env()) else {
        panic!("asks");
    };
    assert_eq!(req.prog, "yazi");
    assert_eq!(req.dir.as_deref(), Some("/w/src"));
    assert_eq!(file, Some(PathBuf::from("/tmp/f")));
    assert_eq!(Request::from_json(&req.to_json()), Some(req));
}

#[test]
fn vi_asks_for_the_editor_on_absolute_files() {
    let a = args(&["a.txt", "--", "-b"]);
    let Plan::Ask(req, None) = plan("vi", &a, Path::new("/w"), &env()) else {
        panic!("asks");
    };
    assert_eq!(req.prog, "nvim");
    assert_eq!(req.files, ["/w/a.txt", "/w/-b"]);
}

#[test]
fn nvim_alone_is_an_empty_buffer_and_plus_n_a_line() {
    for (a, files, line) in [
        (vec![], vec![], None),
        (vec!["+12", "a.rs"], vec!["/w/a.rs"], Some(12)),
        (vec!["a.rs", "+3"], vec!["/w/a.rs"], Some(3)),
    ] {
        let Plan::Ask(req, None) = plan("nvim", &args(&a), Path::new("/w"), &env()) else {
            panic!("asks: {a:?}");
        };
        assert_eq!((&req.files, req.line), (&args(&files), line), "{a:?}");
        assert_eq!(Request::from_json(&req.to_json()), Some(req));
    }
}

#[test]
fn answers_read_back() {
    assert_eq!(answer(&refused_json()), None);
    assert_eq!(
        answer(&done_json(0, Some("/w"))),
        Some((0, Some("/w".into())))
    );
}
