//! Tests of the highlighter: the answer decoded into runs, and the Lua shim against a real `nvim --headless --clean` (Rust by its `:syntax` file, plain text not at all).

use std::ffi::OsStr;

use futures::StreamExt;
use rmpv::Value;

use super::{ASK, SHIM, decode::decode, lang_file};
use crate::editor::rpc::{In, Nvim};

#[test]
fn a_step_rows_command_colours_go_halfway_to_its_text_and_lose_bold() {
    let (blue, grey) = (gpui::rgb(0x6688ff), gpui::rgb(0x888888));
    let bold = gpui::HighlightStyle {
        color: Some(blue.into()),
        font_weight: Some(gpui::FontWeight::BOLD),
        ..Default::default()
    };
    let q = super::quieted(&vec![(0..4, bold)], grey.into(), super::QUIET);
    let c = q[0].1.color.map(|c| c.to_rgb()).unwrap_or_default();
    let near = |x: f32, want: u8| (x * 255.0 - f32::from(want)).abs() < 1.0;
    assert!(
        near(c.r, 0x77) && near(c.g, 0x88) && near(c.b, 0xc3),
        "{c:?}: halfway, hue kept"
    );
    assert_eq!(q[0].1.font_weight, None, "a step row is never bold");
    assert_eq!(q[0].0, 0..4);
}

#[test]
fn decodes_runs_and_drops_bad_ranges() {
    let kw = Value::Array(vec![0x77bbff.into(), true.into(), false.into()]);
    let com = Value::Array(vec![(-1).into(), false.into(), true.into()]);
    let nums = |v: &[u64]| Value::Array(v.iter().map(|&x| x.into()).collect());
    let rows = vec![
        nums(&[0, 2, 1, 3, 4, 1, 5, 99, 1, 6, 7, 9]),
        nums(&[0, 4, 2]),
    ];
    let v = Value::Map(vec![
        ("styles".into(), Value::Array(vec![kw, com])),
        ("lines".into(), Value::Array(rows)),
    ]);
    let lines = vec!["fn é() {}".to_string(), "// x".to_string()];
    let s = decode(&v, &lines);
    assert_eq!(s[0].len(), 1);
    assert_eq!(s[0][0].0, 0..2);
    assert_eq!(s[0][0].1.font_weight, Some(gpui::FontWeight::SEMIBOLD));
    assert_eq!(s[1][0].1.color, None);
    assert!(decode(&Value::Nil, &lines).is_empty());
}

#[test]
fn languages_name_files() {
    let table = [
        ("rust", Some("snippet.rs")),
        ("bash", Some("snippet.sh")),
        ("", None),
    ];
    for (lang, file) in table {
        assert_eq!(lang_file(lang).as_deref(), file, "{lang}");
    }
}

fn ask(
    nvim: &Nvim,
    rx: &mut futures::channel::mpsc::UnboundedReceiver<In>,
    file: &str,
    line: &str,
) -> Vec<String> {
    let lines = vec![line.to_string()];
    let arr = Value::Array(vec![line.into()]);
    nvim.lua(ASK, vec!["1".into(), file.into(), arr, "dark".into()]);
    loop {
        match futures::executor::block_on(rx.next()) {
            Some(In::Notify(m, a)) if m == "valerie_syntax" => {
                let s = decode(&a[1], &lines);
                let s = s.first().cloned().unwrap_or_default();
                return s.iter().map(|(r, _)| line[r.clone()].to_string()).collect();
            }
            Some(In::Exited) | None => panic!("nvim quit"),
            _ => {}
        }
    }
}

#[test]
fn nvim_colours_rust_and_not_plain_text() {
    let args = ["--headless", "--clean", "--cmd", "syntax on"].map(OsStr::new);
    let (nvim, mut rx) = Nvim::spawn(&args, &std::env::temp_dir()).expect("nvim");
    nvim.lua(SHIM, vec![]);
    let words = ask(&nvim, &mut rx, "a.rs", "fn main() { let s = \"x\"; } // c");
    assert!(words.iter().any(|w| w == "fn"), "{words:?}");
    assert!(words.iter().any(|w| w.contains("// c")), "{words:?}");
    assert!(ask(&nvim, &mut rx, "notes.zzz", "fn main() {}").is_empty());
}
