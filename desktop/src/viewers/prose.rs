//! Source words with zero-based byte columns for forward and inverse paper search.
use super::sync::norm_tokens;

#[derive(Clone, Debug, PartialEq)]
pub struct SrcTok {
    pub text: String,
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Markup,
    Code(usize),
    Math,
}

pub fn typst_tokens(src: &str) -> Vec<SrcTok> {
    let mut stack = vec![Mode::Markup];
    let mut out = Vec::new();
    for (n, line) in src.lines().enumerate() {
        if line.trim().is_empty() {
            stack.truncate(1);
        }
        if stack.len() == 1
            && ["#set ", "#show ", "#let ", "#import ", "#include "]
                .iter()
                .any(|prefix| line.trim_start().starts_with(prefix))
        {
            continue;
        }
        let mut rest = line;
        while let Some(c) = rest.chars().next() {
            match *stack.last().unwrap() {
                Mode::Markup if rest.starts_with("//") => break,
                Mode::Markup if c.is_alphanumeric() => {
                    rest = word(rest, line.len(), n, &mut out);
                }
                Mode::Markup => rest = markup(rest, c, &mut stack),
                Mode::Math => {
                    if c == '$' {
                        stack.pop();
                    }
                    rest = &rest[c.len_utf8()..];
                }
                Mode::Code(depth) => {
                    rest = &rest[c.len_utf8()..];
                    match c {
                        '(' => *stack.last_mut().unwrap() = Mode::Code(depth + 1),
                        ')' if depth == 1 => {
                            stack.pop();
                        }
                        ')' => *stack.last_mut().unwrap() = Mode::Code(depth - 1),
                        '[' => stack.push(Mode::Markup),
                        '"' => rest = after_quote(rest),
                        _ => {}
                    }
                }
            }
        }
    }
    out
}

fn after_quote(s: &str) -> &str {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if !escaped && c == '"' {
            return &s[i + 1..];
        }
        escaped = !escaped && c == '\\';
    }
    ""
}

fn markup<'a>(s: &'a str, c: char, stack: &mut Vec<Mode>) -> &'a str {
    let rest = &s[c.len_utf8()..];
    match c {
        '#' | '<' | '@' => {
            let rest =
                rest.trim_start_matches(|x: char| x.is_ascii_alphanumeric() || "_-.:".contains(x));
            if c == '#'
                && let Some(args) = rest.strip_prefix('(')
            {
                stack.push(Mode::Code(1));
                return args;
            }
            return rest;
        }
        '$' => stack.push(Mode::Math),
        ']' if stack.len() > 1 => {
            stack.pop();
        }
        '\\' => return rest.chars().next().map_or("", |x| &rest[x.len_utf8()..]),
        _ => {}
    }
    rest
}

fn word<'a>(s: &'a str, len: usize, line: usize, out: &mut Vec<SrcTok>) -> &'a str {
    let rest = s.trim_start_matches(char::is_alphanumeric);
    for text in norm_tokens(&s[..s.len() - rest.len()]) {
        out.push(SrcTok {
            text,
            line,
            col: len - s.len(),
        });
    }
    rest
}

/// Skip commands, comments, references and math, retaining prose inside formatting commands.
pub fn tex_tokens(src: &str) -> Vec<SrcTok> {
    let mut out = Vec::new();
    let mut math = false;
    for (n, line) in src.lines().enumerate() {
        let mut rest = line;
        while let Some(c) = rest.chars().next() {
            if c.is_alphanumeric() && !math {
                rest = word(rest, line.len(), n, &mut out);
                continue;
            }
            rest = &rest[c.len_utf8()..];
            match c {
                '%' => break,
                '$' => math = !math,
                '\\' => {
                    let args = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
                    let cmd = &rest[..rest.len() - args.len()];
                    rest = args;
                    if cmd.is_empty() {
                        if rest.starts_with(['[', '(']) {
                            math = true;
                        }
                        if rest.starts_with([']', ')']) {
                            math = false;
                        }
                        rest = rest.chars().next().map_or("", |x| &rest[x.len_utf8()..]);
                    } else if matches!(
                        cmd,
                        "begin"
                            | "end"
                            | "label"
                            | "ref"
                            | "eqref"
                            | "cite"
                            | "citep"
                            | "citet"
                            | "includegraphics"
                            | "usepackage"
                            | "documentclass"
                    ) && rest.starts_with('{')
                    {
                        rest = rest.split_once('}').map_or("", |(_, tail)| tail);
                    }
                }
                _ => {}
            }
        }
    }
    out
}
