//! A picker row's kind: its prefix (`>` `@` `#` … the editor's `|` `;` `-` `,` `?`, the emoji's `:`), the word the legend and the prompt tag say, its line icon.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Column,
    /// `#` too: the windows and their columns.
    Window,
    Agent,
    File,
    Action,
    Past,
    Host,
    Grep,
    Buffer,
    Tab,
    Change,
    Commit,
    Branch,
    Stash,
    Line,
    Symbol,
    Diagnostic,
    Keymap,
    Help,
    Emoji,
}

/// Each prefix and what it narrows to, as the sheet's footer lists them.
pub const LEGEND: [(char, &str); 19] = [
    ('>', "actions"),
    ('@', "agents"),
    ('#', "windows, columns"),
    ('/', "files"),
    ('!', "past sessions"),
    ('+', "hosts"),
    ('*', "grep"),
    ('%', "tabs"),
    ('"', "buffers"),
    ('=', "changes"),
    ('<', "commits"),
    ('&', "branches"),
    ('$', "stashes"),
    ('|', "lines"),
    (';', "symbols"),
    ('-', "diagnostics"),
    (',', "keymaps"),
    ('?', "help"),
    (':', "emoji"),
];

impl Kind {
    /// The query's first character that narrows the list to this kind (VS Code's `>`).
    pub fn prefix(self) -> char {
        match self {
            Kind::Action => '>',
            Kind::Agent => '@',
            Kind::Column | Kind::Window => '#',
            Kind::File => '/',
            Kind::Past => '!',
            Kind::Host => '+',
            Kind::Grep => '*',
            Kind::Tab => '%',
            Kind::Buffer => '"',
            Kind::Change => '=',
            Kind::Commit => '<',
            Kind::Branch => '&',
            Kind::Stash => '$',
            Kind::Line => '|',
            Kind::Symbol => ';',
            Kind::Diagnostic => '-',
            Kind::Keymap => ',',
            Kind::Help => '?',
            Kind::Emoji => ':',
        }
    }

    pub(super) fn of_prefix(c: char) -> Option<Kind> {
        [
            Kind::Action,
            Kind::Agent,
            Kind::Column,
            Kind::File,
            Kind::Past,
            Kind::Host,
            Kind::Grep,
            Kind::Buffer,
            Kind::Tab,
            Kind::Change,
            Kind::Commit,
            Kind::Branch,
            Kind::Stash,
            Kind::Line,
            Kind::Symbol,
            Kind::Diagnostic,
            Kind::Keymap,
            Kind::Help,
            Kind::Emoji,
        ]
        .into_iter()
        .find(|k| k.prefix() == c)
    }

    /// The prompt tag's word.
    pub fn title(self) -> &'static str {
        if self == Kind::Column {
            return "windows";
        }
        let at = LEGEND.iter().find(|(c, _)| *c == self.prefix());
        at.map_or("", |(_, w)| w)
    }

    /// The row's line icon (icons_lucide.rs).
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Column => "side",
            Kind::Window => "layout",
            Kind::Agent => "bot",
            Kind::File => "file",
            Kind::Action => "chev-right",
            Kind::Past => "history",
            Kind::Host => "server",
            Kind::Grep => "search",
            Kind::Buffer => "file",
            Kind::Tab => "globe",
            Kind::Change => "diff",
            Kind::Commit => "git-commit",
            Kind::Branch => "branch",
            Kind::Stash => "s-layers",
            Kind::Line => "k-text",
            Kind::Symbol => "braces",
            Kind::Diagnostic => "triangle-alert",
            Kind::Keymap => "keyboard",
            Kind::Help => "ask",
            Kind::Emoji => "smile",
        }
    }

    /// Its rows have a preview beside them (iter-864's `has_preview`; the sheet keeps its full
    /// height), or come as they are typed for.
    pub fn previewed(self) -> bool {
        matches!(
            self,
            Kind::Past
                | Kind::Grep
                | Kind::Change
                | Kind::Commit
                | Kind::Branch
                | Kind::Stash
                | Kind::Symbol
                | Kind::Diagnostic
        )
    }

    /// The editor's scopes and the emoji (iter-864's own pickers): listed only when their prefix is typed.
    pub fn scoped_only(self) -> bool {
        matches!(
            self,
            Kind::Line | Kind::Symbol | Kind::Diagnostic | Kind::Keymap | Kind::Help | Kind::Emoji
        )
    }

    /// Whether a query without a prefix finds it: not the scopes above, nor the past sessions
    /// (iter-864's history picker was its own), which would take Enter from a file's name.
    pub fn unprefixed(self) -> bool {
        self != Kind::Past && !self.scoped_only()
    }
}
