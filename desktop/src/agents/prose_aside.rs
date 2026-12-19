//! Callouts (`> [!NOTE]`) and footnotes (`[^1]` marks, their definitions) read into blocks.

use super::{Block, Callout, Span, Style, Walk};

/// Superscript digits for a numeric footnote label; any other label as written.
pub fn sup(label: &str) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    match label.chars().all(|c| c.is_ascii_digit()) {
        true => label
            .chars()
            .filter_map(|c| c.to_digit(10))
            .map(|d| DIGITS[d as usize])
            .collect(),
        false => format!("[{label}]"),
    }
}

/// A callout kind's title (GitHub's words).
pub fn title(kind: Callout) -> &'static str {
    match kind {
        Callout::Note => "Note",
        Callout::Tip => "Tip",
        Callout::Important => "Important",
        Callout::Warning => "Warning",
        Callout::Caution => "Caution",
    }
}

impl Walk {
    /// A callout opens: its title row now, its paragraphs on the panel after it.
    pub(super) fn callout_start(&mut self, kind: Callout) {
        self.flush();
        self.callout = Some(kind);
        self.out.push(Block::Callout {
            kind,
            spans: vec![Span {
                text: title(kind).into(),
                style: Style::default(),
            }],
            head: true,
            last: false,
        });
    }

    /// The callout's last block closes its panel.
    pub(super) fn callout_end(&mut self) {
        self.flush();
        self.callout = None;
        match self.out.last_mut() {
            Some(Block::Callout { last, .. }) => *last = true,
            Some(Block::Item {
                panel: Some((_, last)),
                ..
            }) => *last = true,
            _ => {}
        }
    }

    pub(super) fn foot_start(&mut self, label: &str) {
        self.flush();
        self.foot = Some(Some(label.to_string()));
    }

    pub(super) fn foot_end(&mut self) {
        self.flush();
        self.foot = None;
    }

    /// A `[^label]` mark: its label raised, in the mark's style.
    pub(super) fn foot_ref(&mut self, label: &str) {
        self.style.foot = true;
        self.push(&sup(label), false);
        self.style.foot = false;
    }

    /// The block a footnote's paragraph starts: its label on the definition's first.
    pub(super) fn foot_block(&self, label: &Option<String>) -> Block {
        Block::Footnote {
            label: label.clone(),
            spans: Vec::new(),
            first: self.feet == 0,
        }
    }

    /// A footnote paragraph was kept: later ones carry no label, nor the rule above.
    pub(super) fn foot_kept(&mut self) {
        self.feet += 1;
        if let Some(label) = self.foot.as_mut() {
            *label = None;
        }
    }
}
