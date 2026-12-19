//! What a reply's Markdown parses into: blocks of styled spans (`Block`, `Span`, `Style`).

use super::{Align, Callout, FigKind, Marker, Picture};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    pub link: Option<String>,
    /// A footnote mark (`[^1]`), its label raised.
    pub foot: bool,
    /// Inline `$…$` math: the text is its TeX.
    pub math: bool,
    /// Markdown's own marks shown at a note's caret (`**`, `## `): small and faint.
    pub mark: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Vec<Span>),
    Heading(u8, Vec<Span>),
    Item {
        depth: u8,
        marker: Marker,
        spans: Vec<Span>,
        /// The first item of a top-level list: set apart from a list just above it.
        first: bool,
        /// Inside a callout: on its kind's panel; `true` closes the panel.
        panel: Option<(Callout, bool)>,
    },
    /// A quote's paragraph, `depth` quotes in (a bar each).
    Quote(u8, Vec<Span>),
    Code {
        lang: String,
        lines: Vec<String>,
    },
    Rule,
    /// A note's front matter: its lines as written.
    Meta(Vec<String>),
    /// Math, a Mermaid or a Graphviz figure: drawn as a picture of its source.
    Figure {
        kind: FigKind,
        src: String,
    },
    /// A picture (`![alt](src)`), drawn as its own block.
    Image(Picture),
    /// A pipe table: its header cells, then its rows; `align` per column.
    Table {
        align: Vec<Align>,
        head: Vec<Vec<Span>>,
        rows: Vec<Vec<Vec<Span>>>,
    },
    /// A callout's row on its kind's panel: the title (`head`: icon and name) or a paragraph;
    /// `last` closes the panel.
    Callout {
        kind: Callout,
        spans: Vec<Span>,
        head: bool,
        last: bool,
    },
    /// A footnote's paragraph: `label` on a definition's first, `first` on the document's first
    /// (a short rule above).
    Footnote {
        label: Option<String>,
        spans: Vec<Span>,
        first: bool,
    },
}
