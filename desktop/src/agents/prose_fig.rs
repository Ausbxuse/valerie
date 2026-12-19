//! Figures in a reply or note: inline `$…$` math (a span), display `$$…$$` math and the
//! ```` ```math ````/`latex`/`tex`, ```` ```mermaid ```` and ```` ```dot ```` fences (blocks).

use super::{Block, Style, Walk};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FigKind {
    /// LaTeX; display (block) or inline (text) style.
    Math {
        display: bool,
    },
    Mermaid,
    Dot,
}

/// The figure a fence's language names.
pub fn of_fence(lang: &str) -> Option<FigKind> {
    match lang.to_ascii_lowercase().as_str() {
        "math" | "latex" | "tex" | "katex" => Some(FigKind::Math { display: true }),
        "mermaid" => Some(FigKind::Mermaid),
        "dot" | "graphviz" => Some(FigKind::Dot),
        _ => None,
    }
}

impl Walk {
    /// Inline `$…$`: a math span (its TeX, no dollars).
    pub(super) fn math(&mut self, tex: &str) {
        let style = self.style.clone();
        self.style = Style {
            math: true,
            ..style.clone()
        };
        self.push(tex, false);
        self.style = style;
    }

    /// Display `$$…$$`: a figure block of its own; the text after it starts a new block.
    pub(super) fn display(&mut self, tex: &str) {
        let resume = self.cur.as_ref().map(|_| self.context_block());
        self.flush();
        self.out.push(Block::Figure {
            kind: FigKind::Math { display: true },
            src: tex.trim().into(),
        });
        self.cur = resume;
    }

    /// A fence ends: a figure when its language names one, else a code block.
    pub(super) fn code_end(&mut self) {
        let Some((lang, body)) = self.code.take() else {
            return;
        };
        let body = body.trim_end_matches('\n');
        self.out.push(match of_fence(&lang) {
            Some(kind) => Block::Figure {
                kind,
                src: body.into(),
            },
            None => Block::Code {
                lang,
                lines: body.lines().map(str::to_string).collect(),
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Block, blocks};
    use super::FigKind;

    #[test]
    fn math_and_diagrams_are_figures() {
        let b = blocks(
            "Energy $E = mc^2$ here.\n\n$$\\int_0^1 x\\,dx$$\n\n```mermaid\ngraph TD\nA-->B\n```\n\n```dot\ndigraph { a -> b }\n```\n\n```rust\nfn x() {}\n```",
        );
        let Block::Para(p) = &b[0] else {
            panic!("{b:?}")
        };
        let math: Vec<&str> = p
            .iter()
            .filter(|s| s.style.math)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(math, ["E = mc^2"]);
        assert!(p.iter().all(|s| !s.text.contains('$')), "{p:?}");
        let fig = |kind, src: &str| Block::Figure {
            kind,
            src: src.into(),
        };
        let display = FigKind::Math { display: true };
        assert_eq!(b[1], fig(display, "\\int_0^1 x\\,dx"));
        assert_eq!(b[2], fig(FigKind::Mermaid, "graph TD\nA-->B"));
        assert_eq!(b[3], fig(FigKind::Dot, "digraph { a -> b }"));
        assert!(matches!(&b[4], Block::Code { lang, .. } if lang == "rust"));
        let mid = blocks("Before $$x^2$$ after");
        assert_eq!(mid.len(), 3, "{mid:?}");
        assert_eq!(mid[1], fig(display, "x^2"));
    }
}
