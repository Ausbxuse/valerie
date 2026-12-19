//! The picker's file and grep previews. Wait briefly before fetching so holding Down skips
//! intermediate files, and drop the task when the selection changes.
use std::path::PathBuf;
use std::time::Duration;

use gpui::{Context, Div, Task, div, prelude::*, px};

use super::git::At;
use super::item::{Go, Kind};
use super::view::PickerView;
use crate::files::preview::{self, Preview};
use crate::theme::{Theme, size};

#[derive(Default)]
pub struct Side {
    pub hidden: bool,
    target: Option<(PathBuf, u32)>,
    shown: Option<Preview>,
    job: Option<Task<()>>,
}

impl PickerView {
    pub(super) fn file_preview(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let selected = self.state.selected()?;
        let target = match (&selected.kind, &selected.go) {
            (Kind::File | Kind::Buffer, Go::File(path)) => (path.clone(), 0),
            (Kind::Grep, Go::Line(path, line)) => (path.clone(), *line),
            _ => return None,
        };
        let side = &mut self.file;
        if side.target.as_ref() != Some(&target) {
            side.target = Some(target.clone());
            side.shown = None;
            let at = self.git.at.clone().unwrap_or_default();
            let (path, line) = target.clone();
            side.job = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(60))
                    .await;
                let preview = cx
                    .background_spawn(async move { read(at, path, line) })
                    .await;
                let _ = this.update(cx, |v, cx| {
                    v.file.shown = Some(preview);
                    cx.notify();
                });
            }));
        }
        let panel = super::sheet::side(theme);
        Some(match &side.shown {
            Some(Preview::About(s)) => panel.child(s.clone()),
            Some(Preview::Picture(path)) => panel.child(crate::files::panes::picture(path)),
            Some(Preview::Text(lines)) => {
                let highlight = target.1.saturating_sub(1).min(8) as usize;
                let rows = lines.iter().enumerate().map(|(i, line)| {
                    div()
                        .min_h(px(size::CODE_LINE()))
                        .whitespace_nowrap()
                        .when(target.1 != 0 && i == highlight, |d| {
                            d.bg(theme.pick_sel).text_color(theme.text)
                        })
                        .child(line.clone())
                });
                panel.font_family(crate::fonts::MONO).children(rows)
            }
            None => panel,
        })
    }
}

fn read(at: At, path: PathBuf, line: u32) -> Preview {
    if line == 0 && at.host.is_none() {
        return preview::read(&path);
    }
    let first = line.saturating_sub(8).max(1);
    let path = crate::term::control::quote(&path.to_string_lossy());
    let cmd = format!(
        "sed -n '{first},{}p;{}q' -- {path} | head -c 16384",
        first + 60,
        first + 60
    );
    match at.command(&cmd).stdin(std::process::Stdio::null()).output() {
        Ok(out) if !out.stdout.contains(&0) => Preview::Text(
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .map(|l| l.replace('\t', "    "))
                .collect(),
        ),
        Ok(_) => Preview::About("Binary file".into()),
        Err(e) => Preview::About(e.to_string()),
    }
}
