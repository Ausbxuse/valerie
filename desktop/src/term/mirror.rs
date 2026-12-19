//! Another tmux's pane shown in a terminal view (an agent's own): the commands aimed at it by
//! name, since the client's current pane is the user's, and its window sized by id.

/// The pane and its window (`%5`, `@3`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    pub pane: String,
    pub window: String,
}

impl Mirror {
    /// `send-keys` lines go to the mirrored pane; the column's own client keeps its current one.
    pub fn aim(mirror: Option<&Mirror>, line: String) -> String {
        match (mirror, line.strip_prefix("send-keys ")) {
            (Some(m), Some(rest)) => format!("send-keys -t {} {rest}", m.pane),
            _ => line,
        }
    }

    /// Sizes the shown window: the mirror's by id, else the client's.
    pub fn size_line(mirror: Option<&Mirror>, cols: u16, rows: u16) -> String {
        match mirror {
            Some(m) => format!("refresh-client -C '{}:{cols}x{rows}'", m.window),
            None => format!("refresh-client -C {cols}x{rows}"),
        }
    }
}
