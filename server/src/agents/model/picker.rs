//! Claude Code's `/model` picker read off its pane: the rows, the one selected, the effort its
//! slider shows; and whether its input box is empty (no draft, no menu) so `/model` may be typed.

/// The effort levels in the slider's order.
pub const EFFORTS: [&str; 6] = ["low", "medium", "high", "xhigh", "max", "ultracode"];

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub label: String,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    pub rows: Vec<Row>,
    pub selected: String,
    /// The slider's level (one of `EFFORTS`, or the unknown words as shown); `None` without one.
    pub effort: Option<String>,
}

/// The picker on `screen`, when its heading, its session-only hint and one selected row show.
pub fn picker(screen: &str) -> Option<Picker> {
    let lines: Vec<&str> = screen.lines().collect();
    let head = lines.iter().rposition(|l| l.trim() == "Select model")?;
    let body = &lines[head + 1..];
    body.iter()
        .find(|l| l.contains("s to use this session only"))?;
    let (mut rows, mut selected) = (Vec::new(), Vec::new());
    for line in body {
        if let Some((row, on)) = row(line) {
            if on {
                selected.push(row.label.clone());
            }
            rows.push(row);
        }
    }
    let unique = rows
        .iter()
        .all(|r| rows.iter().filter(|o| o.label == r.label).count() == 1);
    if selected.len() != 1 || rows.is_empty() || rows.len() > 20 || !unique {
        return None;
    }
    let effort = body.iter().find_map(|l| effort(l));
    Some(Picker {
        rows,
        selected: selected.remove(0),
        effort,
    })
}

/// `❯ 2. Opus 4.5 ✔   Most capable`: the row and whether it is selected.
fn row(line: &str) -> Option<(Row, bool)> {
    let t = line.trim_start();
    let on = t.starts_with('❯');
    let t = t.trim_start_matches('❯').trim_start();
    let t = t.trim_start_matches(['↑', '↓']).trim_start();
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let rest = t[digits..].strip_prefix(". ").filter(|_| digits > 0)?;
    let (label, description) = match rest.find("  ") {
        Some(at) => (&rest[..at], rest[at..].trim()),
        None => (rest, ""),
    };
    let label = label.replace('✔', "").trim().to_owned();
    let description = description.to_owned();
    Some((Row { label, description }, on))
}

/// `◐ Extra high effort (default) ← → to adjust`: the level, as `EFFORTS` names it.
fn effort(line: &str) -> Option<String> {
    let t = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    let at = t.to_lowercase().find(" effort")?;
    let words = t[..at].to_lowercase();
    let n = words.split(' ').count();
    if words.is_empty() || n > 2 || !words.chars().all(|c| c.is_ascii_alphabetic() || c == ' ') {
        return None;
    }
    Some(match words.as_str() {
        "extra high" => "xhigh".into(),
        "maximum" => "max".into(),
        w => w.to_owned(),
    })
}

/// An empty input box: a `❯` line between two rules with nothing typed after the mark (a dim
/// suggestion in `styled`, the same line with its escapes, does not count as typed).
pub fn empty_box(screen: &str, styled: &str) -> bool {
    let lines: Vec<&str> = screen.lines().collect();
    let rule = |i: usize| lines.get(i).is_some_and(|l| is_rule(l));
    let Some(at) = (1..lines.len())
        .rev()
        .find(|&i| lines[i].starts_with('❯') && rule(i - 1) && rule(i + 1))
    else {
        return false;
    };
    lines[at][3..].trim().is_empty() || styled.lines().nth(at).is_some_and(only_dim)
}

fn is_rule(line: &str) -> bool {
    let t = line.trim_end();
    t.chars().count() >= 8 && t.chars().all(|c| c == '─' || c == '━')
}

/// Everything after the `❯` in this styled line is drawn dim (SGR 2).
fn only_dim(line: &str) -> bool {
    let (mut dim, mut mark, mut rest) = (false, false, line);
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix("\x1b[") {
            let end = after.find('m').unwrap_or(after.len());
            for code in after[..end].split(';') {
                match code {
                    "2" => dim = true,
                    "0" | "22" | "" => dim = false,
                    _ => {}
                }
            }
            rest = after.get(end + 1..).unwrap_or("");
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        if !mark {
            mark = c == '❯';
        } else if !c.is_whitespace() && !dim {
            return false;
        }
        rest = &rest[c.len_utf8()..];
    }
    mark
}
