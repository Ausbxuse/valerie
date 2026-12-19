//! The palette's "Import windows from the old app": the old app's windows (its files read, never
//! written) added after the windows here with their columns, the shown window kept, then saved.

use std::collections::HashMap;

use gpui::{Context, Window};

use super::view::Shell;
use crate::oldlayout::map::{self, Here};
use crate::oldlayout::read;
use crate::term::{link, remote};

impl Shell {
    pub(super) fn import_old(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((layout, buffers)) = read::load() else {
            eprintln!("import: no old layout at {}", read::path().display());
            return;
        };
        let windows = self.snapshot(cx).windows;
        let live = self.agents.read(cx).state().list.clone();
        let machine = link::this_machine();
        let here = Here {
            machine: &machine,
            live: &live,
            windows: &windows,
            name_of: &read::host_name,
        };
        let mut found = map::windows(&layout, &buffers, &here);
        if found.is_empty() {
            return;
        }
        let mut taken: HashMap<Option<String>, Vec<usize>> = HashMap::new();
        let back = self.desks.at();
        let mut parked = self.take_live();
        self.desks.go(windows.len() - 1, &mut parked);
        self.put_live(parked);
        for win in &mut found {
            let host = (win.host.as_deref().map(remote::alias)).filter(|h| *h != machine);
            let on = taken.entry(host.map(str::to_string)).or_insert_with(|| {
                let mut on = host.map_or_else(|| link::taken_here(link::SERVER), remote::taken_on);
                on.extend(self.used_terms(host));
                on
            });
            map::number_terms(win, on);
            self.restore_window(1, win, window, cx);
        }
        self.go_desk(back, window, cx);
    }
}
