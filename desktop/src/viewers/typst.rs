//! A typst source shown as its PDF: `typst compile` writes it to a temporary folder (off the UI
//! thread), and a failed compile says its first error.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::tools;

/// Where `source`'s PDF goes: one file per source, in the runtime (else temporary) folder.
fn output(source: &Path) -> PathBuf {
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
    let stem = source.file_stem().and_then(|s| s.to_str()).unwrap_or("doc");
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    dir.join("valerie-typst")
        .join(format!("{stem}-{:016x}.pdf", h.finish()))
}

pub fn latex(source: &Path) -> bool {
    source.extension().is_some_and(|s| s == "tex")
}

/// Compile in a private output directory. Ignore project and user rc files and disable shell escapes.
fn latex_pdf(source: &Path, out: &Path) -> Result<PathBuf, String> {
    let dir = out.with_extension("latex");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let source = source.canonicalize().map_err(|e| e.to_string())?;
    let run = Command::new("latexmk")
        .current_dir(source.parent().ok_or("missing source folder")?)
        .args([
            "-norc",
            "-pdf",
            "-no-shell-escape",
            "-interaction=nonstopmode",
            "-halt-on-error",
        ])
        .arg(format!("-outdir={}", dir.display()))
        .arg(&source)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("latexmk: {e}"))?;
    let pdf = dir
        .join(source.file_name().ok_or("missing source name")?)
        .with_extension("pdf");
    if run.status.success() && pdf.is_file() {
        Ok(pdf)
    } else {
        let log = String::from_utf8_lossy(&run.stdout);
        Err(log
            .lines()
            .find(|l| l.starts_with('!'))
            .unwrap_or("LaTeX compilation failed")
            .to_owned())
    }
}

/// Compiles `source`; the PDF's path, or typst's first error.
pub fn compile(source: &Path) -> Result<PathBuf, String> {
    let out = output(source);
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    if latex(source) {
        return latex_pdf(source, &out);
    }
    let ran = Command::new(tools::typst())
        .arg("compile")
        .arg(source)
        .arg(&out)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("typst: {e}"))?;
    if ran.status.success() {
        Ok(out)
    } else {
        Err(first_error(&String::from_utf8_lossy(&ran.stderr)))
    }
}

/// `error: unknown variable: x` and the `┌─ main.typ:3:1` line under it.
fn first_error(stderr: &str) -> String {
    let mut lines = stderr.lines().map(str::trim).filter(|l| !l.is_empty());
    let Some(first) = lines.next() else {
        return "typst failed".into();
    };
    match lines.find(|l| l.starts_with("┌─")) {
        Some(at) => format!("{first} ({})", at.trim_start_matches("┌─").trim()),
        None => first.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{first_error, output};
    use std::path::Path;

    #[test]
    fn errors_and_outputs() {
        let err = "error: unknown variable: x\n  ┌─ main.typ:3:1\n  │\n3 │ #x\n  │  ^\n";
        assert_eq!(
            first_error(err),
            "error: unknown variable: x (main.typ:3:1)"
        );
        assert_eq!(
            first_error("error: file not found\n"),
            "error: file not found"
        );
        assert_eq!(first_error(""), "typst failed");
        let a = output(Path::new("/w/a/main.typ"));
        let b = output(Path::new("/w/b/main.typ"));
        assert_ne!(a, b, "one PDF per source");
        assert!(a.to_string_lossy().ends_with(".pdf"));
    }
}
