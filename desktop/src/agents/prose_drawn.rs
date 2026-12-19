//! Tables and boxes drawn with box characters (a reply taken from a terminal) as Markdown before it is parsed: a drawn table becomes a pipe table, any other drawing a code block.
//!
//! API: `undraw(text) -> Cow<str>`. As iter-864's model/drawn.rs: a run of two or more drawn
//! lines outside a code fence; a row wrapped over several lines is one row (the lines between
//! two rules, or, when only the header is ruled off, a line whose first cell is empty).

use std::borrow::Cow;

fn drawn(line: &str) -> bool {
    line.trim_start().starts_with([
        '┌', '├', '└', '│', '┏', '┣', '┗', '┃', '╭', '╰', '╔', '╠', '╚', '║',
    ])
}

fn is_bar(c: char) -> bool {
    matches!(c, '│' | '┃' | '║')
}

/// `text` with its drawn tables and boxes as Markdown; borrowed when it has none.
pub fn undraw(text: &str) -> Cow<'_, str> {
    if !text.lines().any(drawn) {
        return Cow::Borrowed(text);
    }
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut fence: Option<&str> = None;
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            }
        } else {
            fence = ["```", "~~~"].into_iter().find(|f| t.starts_with(f));
            let n = lines[i..].iter().take_while(|l| drawn(l)).count();
            if n >= 2 {
                out.push(String::new());
                out.extend(markdown(&lines[i..i + n]));
                out.push(String::new());
                i += n;
                continue;
            }
        }
        out.push(lines[i].to_string());
        i += 1;
    }
    Cow::Owned(out.join("\n"))
}

/// A drawn run as a pipe table, or fenced as code when it is no table.
fn markdown(run: &[&str]) -> Vec<String> {
    table(run).unwrap_or_else(|| {
        let mut code = vec!["```".to_string()];
        code.extend(run.iter().map(|l| l.to_string()));
        code.push("```".into());
        code
    })
}

/// The run's rows, grouped between rules; None for a tree ("├── src") or a cell-less line.
fn groups<'a>(run: &[&'a str]) -> Option<Vec<Vec<Vec<&'a str>>>> {
    let mut groups: Vec<Vec<Vec<&str>>> = vec![Vec::new()];
    for l in run {
        let t = l.trim();
        if t.starts_with(is_bar) {
            let inner = t.strip_prefix(is_bar)?.strip_suffix(is_bar)?;
            groups
                .last_mut()?
                .push(inner.split(is_bar).map(str::trim).collect());
        } else if t.chars().any(char::is_alphanumeric) {
            return None;
        } else {
            groups.push(Vec::new());
        }
    }
    groups.retain(|g| !g.is_empty());
    Some(groups)
}

/// A drawn table's lines as a pipe table; None when they are no table: one column, or a row
/// whose cells do not match the others'.
fn table(run: &[&str]) -> Option<Vec<String>> {
    let groups = groups(run)?;
    let cols = groups.first()?.first()?.len();
    if groups.len() < 2 || cols < 2 || groups.iter().flatten().any(|r| r.len() != cols) {
        return None;
    }
    let by_line = groups.len() == 2;
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (gi, g) in groups.iter().enumerate() {
        for (li, line) in g.iter().enumerate() {
            if li == 0 || by_line && gi == 1 && !line[0].is_empty() {
                rows.push(vec![String::new(); cols]);
            }
            let row = rows.last_mut()?;
            for (cell, part) in row.iter_mut().zip(line).filter(|(_, p)| !p.is_empty()) {
                if !cell.is_empty() {
                    cell.push(' ');
                }
                cell.push_str(&part.replace('|', "\\|"));
            }
        }
    }
    let mut md: Vec<String> = rows
        .iter()
        .map(|r| format!("| {} |", r.join(" | ")))
        .collect();
    md.insert(1, format!("|{}", "---|".repeat(cols)));
    Some(md)
}

#[cfg(test)]
mod tests {
    use super::super::{Block, blocks};

    fn cells(b: &Block) -> Vec<Vec<String>> {
        let Block::Table { head, rows, .. } = b else {
            panic!("{b:?}")
        };
        let text = |c: &Vec<super::super::Span>| c.iter().map(|s| s.text.as_str()).collect();
        std::iter::once(head)
            .chain(rows)
            .map(|r| r.iter().map(text).collect())
            .collect()
    }

    #[test]
    fn a_ruled_table_joins_wrapped_lines() {
        let md = "Ideas:\n\n┌─────┬──────────────┬──────────────────┐\n│ #   │ Idea         │ How it reads     │\n├─────┼──────────────┼──────────────────┤\n│ 0   │ Old C4a (for │ Tinted band plus │\n│     │ reference)   │ a hairline       │\n├─────┼──────────────┼──────────────────┤\n│ 3   │ VS Code line │ A short ink line │\n└─────┴──────────────┴──────────────────┘\n\nOption 8 works.";
        let b = blocks(md);
        assert_eq!(b.len(), 3, "{b:?}");
        let c = cells(&b[1]);
        assert_eq!(c[0], ["#", "Idea", "How it reads"]);
        assert_eq!(
            c[1],
            [
                "0",
                "Old C4a (for reference)",
                "Tinted band plus a hairline"
            ]
        );
        assert_eq!(c[2], ["3", "VS Code line", "A short ink line"]);
    }

    #[test]
    fn a_header_ruled_table_keeps_its_rows() {
        let b = blocks(
            "x\n┌───┬────┐\n│ a │ b  │\n├───┼────┤\n│ 1 │ p  │\n│   │ q  │\n│ 2 │ r|s │\n└───┴────┘\ny",
        );
        assert_eq!(cells(&b[1]), [["a", "b"], ["1", "p q"], ["2", "r|s"]]);
        assert!(matches!(&b[2], Block::Para(_)));
    }

    #[test]
    fn other_drawings_are_code() {
        for (s, n) in [
            ("see:\n├── src\n└── docs", 2),
            ("┌─────┐\n│ box │\n└─────┘", 3),
        ] {
            let b = blocks(s);
            assert!(
                matches!(b.last(), Some(Block::Code { lines, .. }) if lines.len() == n),
                "{b:?}"
            );
        }
        let b = blocks("```\n│ a │ b │\n├───┼───┤\n│ 1 │ 2 │\n```");
        assert!(
            matches!(&b[..], [Block::Code { lines, .. }] if lines.len() == 3),
            "{b:?}"
        );
    }
}
