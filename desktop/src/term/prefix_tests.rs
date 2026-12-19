//! The tmux config reader: words, key names, the prefix, and the bound commands' meanings.

use super::*;

#[test]
fn words_and_keys() {
    let w = split_words(r#"bind -N "Send it" C-f send-prefix # trailing"#);
    assert_eq!(w, ["bind", "-N", "Send it", "C-f", "send-prefix",]);
    let w = split_words(r#"bind '"' split-window \; x { if -F a { b } }"#);
    assert_eq!(w, ["bind", "\"", "split-window", ";", "x", " if -F a  b  "]);
    assert!(split_words("# a comment").is_empty());
    let table = [
        ("C-f", "ctrl+f"),
        ("M-Enter", "alt+enter"),
        ("Space", "space"),
        ("Y", "Y"),
        ("PPage", "pageup"),
        ("C-M-x", "ctrl+alt+x"),
        ("-", "-"),
    ];
    for (tmux, want) in table {
        assert_eq!(spell(tmux), want, "{tmux}");
    }
}

#[test]
fn the_users_config() {
    let c = Config::parse(
        "unbind C-b\nset -g prefix C-f\nbind -N \"Send the prefix\" \\\n  C-f send-prefix\n\
         bind -n M-a run-shell x\nbind r source-file ~/.config/tmux/tmux.conf\n\
         bind Enter run-shell \"~/.local/bin/tmux/workbench.sh new\"\nbind -T copy-mode-vi v x\n",
    );
    assert_eq!((c.tmux.as_str(), c.key.as_str()), ("C-f", "ctrl+f"));
    assert_eq!(c.title, "After the prefix, Ctrl-f");
    let send = Bound::Act(Prefix::PassThrough);
    assert_eq!(c.lookup("ctrl+f"), Some(Some(&send)));
    let new = Bound::Act(Prefix::Window(Action::NewDesk));
    assert_eq!(c.lookup("enter"), Some(Some(&new)));
    assert_eq!(c.lookup("r"), Some(None));
    assert_eq!(c.lookup("ctrl+b"), Some(None));
    assert_eq!(c.lookup("v"), None);
    assert_eq!(c.lookup("alt+a"), None);
    assert_eq!(Config::parse("").key, "ctrl+f");
}

#[test]
fn commands_by_meaning() {
    let t = |s: &str| translate(&split_words(s));
    let act = |p| Some(Bound::Act(p));
    let win = |a| act(Prefix::Window(a));
    assert_eq!(t("split-window -h"), win(Action::NewTerminal));
    assert_eq!(t("resize-pane -Z"), win(Action::Maximise));
    assert_eq!(t("resize-pane -L 3"), None);
    assert_eq!(
        t("confirm-before -p \"kill-pane #P?\" kill-pane"),
        win(Action::Close)
    );
    assert_eq!(t("command-prompt"), act(Prefix::Prompt));
    assert_eq!(
        t("command-prompt -I \"#W\" { rename-window \"%%\" }"),
        win(Action::RenameWindow)
    );
    assert_eq!(
        t("command-prompt { find-window -Z \"%%\" }"),
        act(Prefix::Hints)
    );
    assert_eq!(t("list-keys -N"), win(Action::KeysHelp));
    assert_eq!(t("copy-mode -u"), act(Prefix::Copy));
    assert_eq!(
        t("run-shell -b \"~/.local/bin/tmux/last-command.sh copy\""),
        act(Prefix::SendLast)
    );
    assert_eq!(t("display-popup -E windowizer.sh"), None);
    assert_eq!(
        t("set -g mouse on"),
        Some(Bound::Tmux("set -g mouse on".into()))
    );
}
