//! The editor header's right-hand capsules (iter-864's `editor_caps`): line:col (a prose file's word count instead) and the file's language named as people say it (`rust` → Rust).

/// The capsules for a buffer of `filetype` with the cursor at `line`:`col`; `words` is the
/// note's count when it is followed (prose shows that instead of the position).
pub fn caps(filetype: &str, (line, col): (usize, usize), words: Option<u64>) -> Vec<String> {
    let prose = matches!(filetype, "markdown" | "text");
    let mut v = Vec::new();
    match words.filter(|_| prose) {
        Some(1) => v.push("1 word".to_owned()),
        Some(n) => v.push(format!("{n} words")),
        None if line > 0 => v.push(format!("{line}:{col}")),
        None => {}
    }
    if !filetype.is_empty() {
        v.push(language(filetype));
    }
    v
}

/// A filetype as the language's name (iter-864's `language`).
pub fn language(ft: &str) -> String {
    let known = match ft {
        "markdown" => "Markdown",
        "rust" => "Rust",
        "typst" => "Typst",
        "tex" | "plaintex" => "LaTeX",
        "python" => "Python",
        "lua" => "Lua",
        "toml" => "TOML",
        "json" | "jsonc" => "JSON",
        "yaml" => "YAML",
        "sh" | "bash" | "zsh" => "Shell",
        "javascript" => "JavaScript",
        "typescript" => "TypeScript",
        "c" => "C",
        "cpp" => "C++",
        "nix" => "Nix",
        "html" => "HTML",
        "css" => "CSS",
        "text" => "Plain Text",
        "gitcommit" => "Git Commit",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    let mut c = ft.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_shows_the_position_prose_its_words() {
        assert_eq!(caps("rust", (412, 18), None), ["412:18", "Rust"]);
        assert_eq!(caps("rust", (412, 18), Some(9)), ["412:18", "Rust"]);
        assert_eq!(
            caps("markdown", (3, 1), Some(1204)),
            ["1204 words", "Markdown"]
        );
        assert_eq!(caps("markdown", (3, 1), Some(1)), ["1 word", "Markdown"]);
        assert_eq!(caps("markdown", (3, 1), None), ["3:1", "Markdown"]);
        assert_eq!(caps("", (0, 0), None), Vec::<String>::new());
        assert_eq!(caps("", (2, 5), None), ["2:5"]);
    }

    #[test]
    fn languages_are_named_as_people_say_them() {
        assert_eq!(
            (language("rust"), language("cpp"), language("odin")),
            ("Rust".into(), "C++".into(), "Odin".into())
        );
    }
}
