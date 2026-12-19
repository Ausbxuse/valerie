//! Instrument the agent build's theme dimensions. The shipped app compiles the original modules.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_LIVE").is_none() {
        return;
    }
    let mut output = String::new();
    for name in [
        "size",
        "size_chrome",
        "size_note",
        "size_panels",
        "size_status",
        "size_tools",
    ] {
        let path = format!("src/theme/{name}.rs");
        println!("cargo:rerun-if-changed={path}");
        output.push_str(&format!("pub mod {name} {{\n"));
        for line in fs::read_to_string(path).unwrap().lines() {
            output.push_str(line);
            output.push('\n');
            if let Some(key) = line
                .strip_prefix("pub fn ")
                .and_then(|s| s.strip_suffix("() -> f32 {"))
                && key.starts_with(|c: char| c.is_ascii_uppercase())
            {
                output.push_str(&format!(
                    "if let Some(value) = crate::live::get({key:?}) {{ return value; }}\n"
                ));
            }
        }
        output.push_str("}\n");
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("sizes.rs"),
        output,
    )
    .unwrap();
}
