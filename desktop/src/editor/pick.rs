//! The picker's nvim scopes on the editor's side: asks pick.lua for a scope's rows (they come back as `Ask::Rows`) and goes where a picked row says: a line of the shown buffer, a help tag, a keymap typed, a picture embedded.

use rmpv::Value;

use super::view::EditorView;

impl EditorView {
    /// Asks for the rows of scope `kind` (pick.lua's names); nothing without nvim.
    pub fn pick(&self, kind: &str) {
        if let Some(s) = &self.session {
            s.nvim.lua("valerie_pick(...)", vec![kind.into()]);
        }
    }

    pub fn quickfix(&self, rows: &[crate::picker::item::Item]) {
        let Some(s) = &self.session else { return };
        let entries = rows.iter().filter_map(|it| {
            let (file, line, col) = it.go.place()?;
            let path = file
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            Some(Value::Array(vec![
                path.into(),
                line.max(1).into(),
                col.max(1).into(),
                it.label.as_str().into(),
            ]))
        });
        s.nvim.lua(
            "valerie_quickfix(...)",
            vec![Value::Array(entries.collect())],
        );
    }

    /// The shown buffer's `line` (1-based) at `col` (1-based; 0 the first non-blank), centred.
    pub fn pick_line(&self, line: u32, col: u32) {
        if let Some(s) = &self.session {
            s.nvim
                .lua("valerie_pick_line(...)", vec![line.into(), col.into()]);
        }
    }

    /// `![](path)` below the cursor.
    pub fn embed(&self, path: &std::path::Path) {
        if let Some(s) = &self.session {
            let path = path.to_string_lossy().into_owned();
            s.nvim.lua("valerie_media(...)", vec![path.into()]);
        }
    }

    /// `:help tag`.
    pub fn help(&self, tag: &str) {
        if let Some(s) = &self.session {
            let code = "pcall(vim.cmd.help, ...)";
            s.nvim.lua(code, vec![Value::from(tag)]);
        }
    }
}
