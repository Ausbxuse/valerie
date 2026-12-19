//! Clashes: nvim maps and completion tables read with their modes and descriptions, tmux's root
//! table only, and the tmux keys that mean the app's own action left out.

use super::*;

fn chord(s: &str) -> Bound {
    bind::parse(s).unwrap()
}

#[test]
fn nvim_maps_and_tables() {
    let lua = r#"
vim.keymap.set('n', '<C-k>', vim.lsp.buf.hover, { desc = 'Hover' })
vim.keymap.set({ 'n', 'i' }, '<M-x>', function()
  run()
end, { desc = 'Run it' })
vim.keymap.set('n', 'gd', vim.lsp.buf.definition, { desc = 'not a chord' })
-- vim.keymap.set('n', '<C-q>', x, { desc = 'commented' })
  ['<C-s>'] = { 'show' },
"#;
    let got = parse_nvim(lua);
    let want = [
        (chord("ctrl+k"), "nvim · normal", "Hover"),
        (chord("alt+x"), "nvim · normal, insert", "Run it"),
        (chord("ctrl+s"), "nvim · insert", "completion menu"),
    ];
    let got: Vec<_> = got
        .iter()
        .map(|e| (e.chord.clone(), e.place.as_str(), e.what.as_str()))
        .collect();
    assert_eq!(got, want);
    assert_eq!(nvim_chord("<A-h>"), Some(chord("alt+h")));
    assert_eq!(
        nvim_chord("<S-Tab>"),
        None,
        "no Ctrl/Alt/Super: no clash possible"
    );
}

#[test]
fn tmux_root_table_only() {
    let conf = "bind -n M-h select-pane -L\nbind -T root M-x run-shell 'x.sh'\nbind c new-window\nbind -T copy-mode-vi C-v send -X\n# bind -n M-q kill-server\n";
    let got = parse_tmux(conf);
    let chords: Vec<_> = got.iter().map(|e| e.chord.clone()).collect();
    assert_eq!(chords, [chord("alt+h"), chord("alt+x")]);
    assert_eq!(got[1].what, "x.sh");
    let long = "run-shell -b ~/.local/bin/tmux/pane-manager.sh close";
    assert_eq!(shorten(long), "pane-manager.sh close");
    assert_eq!(shorten(&"x".repeat(60)), format!("{}…", "x".repeat(48)));
}

#[test]
fn same_meaning_is_no_clash() {
    let tmux = |what: &str| External {
        chord: chord("alt+h"),
        place: "tmux".into(),
        what: what.into(),
    };
    assert!(!clashes("focus.left", &tmux("select-pane -L")));
    assert!(clashes("focus.left", &tmux("kill-pane")));
    let nvim = External {
        chord: chord("alt+h"),
        place: "nvim · normal".into(),
        what: "select-pane -l".into(),
    };
    assert!(clashes("focus.left", &nvim));
}
