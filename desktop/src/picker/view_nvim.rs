//! The picker's editor scopes in the view: a query narrowed to lines, symbols, diagnostics,
//! keymaps or help asks the window's editor for them once (the emoji are the app's own), its rows land in the sheet, and a
//! symbol or a diagnostic shows its lines beside the rows (iter-864's preview), its line lit.

use std::collections::HashSet;

use gpui::{Context, Div, div, prelude::*, px};
use rmpv::Value;

use super::item::{Go, Kind};
use super::nvim::{self, Rows};
use super::view::{PickerEvent, PickerView};
use crate::fonts;
use crate::theme::{Theme, size};

/// The scopes asked for and the lines their previews show.
#[derive(Default)]
pub struct Nvim {
    asked: HashSet<Kind>,
    /// The scopes whose rows came.
    pub(super) came: HashSet<Kind>,
    lines: Vec<String>,
    around: Vec<(Go, u32, Vec<String>)>,
}

/// Lines a preview shows above the row's own.
const ABOVE: u32 = 4;

impl PickerView {
    /// The query may name an editor scope not yet asked for: the shell is asked for its rows.
    pub fn follow_nvim(&mut self, cx: &mut Context<Self>) {
        let Some(kind) = self.state.scope().filter(|k| k.scoped_only()) else {
            return;
        };
        match (self.nvim.asked.insert(kind), kind) {
            (true, Kind::Emoji) => {
                self.nvim.came.insert(kind);
                self.state.extend(super::emoji::rows());
            }
            (true, _) => {
                if let Some(name) = nvim::name_of(kind) {
                    cx.emit(PickerEvent::Want(name));
                }
            }
            _ => {}
        }
    }

    /// Rows of `kind` the shell made itself (a PDF's outline), in place of any before.
    pub fn own_rows(&mut self, kind: Kind, items: Vec<super::item::Item>, cx: &mut Context<Self>) {
        self.nvim.came.insert(kind);
        self.state.drop_kind(kind);
        self.state.extend(items);
        cx.notify();
    }

    /// The editor's rows of scope `name` (pick.lua's answer), in place of any it sent before.
    pub fn nvim_rows(&mut self, name: &str, args: &[Value], cx: &mut Context<Self>) {
        let Some(kind) = nvim::kind_of(name) else {
            return;
        };
        let Rows {
            items,
            lines,
            around,
        } = nvim::rows(kind, args);
        self.nvim.came.insert(kind);
        self.state.drop_kind(kind);
        self.state.extend(items);
        match kind {
            Kind::Symbol => self.nvim.lines = lines,
            Kind::Diagnostic => self.nvim.around = around,
            _ => {}
        }
        cx.notify();
    }

    /// The selected symbol's or diagnostic's lines, numbered, its own line lit.
    pub(super) fn nvim_preview(&self, t: &Theme) -> Option<Div> {
        let it = self.state.selected()?;
        let (first, lines, at) = match (it.kind, &it.go) {
            (Kind::Symbol, Go::BufLine(line, _)) => {
                let first = line.saturating_sub(ABOVE).max(1);
                let lines = self.nvim.lines.iter().skip(first as usize - 1);
                (first, lines.take(40).cloned().collect(), *line)
            }
            (Kind::Diagnostic, go @ (Go::Line(_, line) | Go::BufLine(line, _))) => {
                let (_, first, lines) = self.nvim.around.iter().find(|(g, ..)| g == go)?;
                (*first, lines.clone(), *line)
            }
            _ => return None,
        };
        let w = (first as usize + lines.len()).to_string().len();
        let row = |(n, l): (usize, String)| {
            let n = first + n as u32;
            div()
                .flex()
                .min_h(px(size::CODE_LINE()))
                .when(n == at, |d| d.bg(t.pick_sel).text_color(t.text))
                .child(
                    div()
                        .flex_none()
                        .text_color(t.text_3)
                        .child(format!("{n:>w$}  ")),
                )
                .child(l.replace('\t', "    "))
        };
        Some(
            super::sheet::side(t)
                .font_family(fonts::MONO)
                .whitespace_nowrap()
                .children(lines.into_iter().enumerate().map(row)),
        )
    }
}
