//! The command lines and formats a column's control-mode client sends tmux.

/// Lines of scrollback read back on attach (alacritty keeps the same).
pub const HISTORY: usize = 10_000;

/// Tells the client each time the shown pane's program or folder changes (`Note::Here`).
pub(super) const HERE: &str =
    "refresh-client -B 'here::#{pane_current_command}:#{pane_current_path}'";

/// Settings for the column's own tmux server (started with `-f /dev/null`).
pub(super) const SETUP: &[&str] = &[
    "set -g status off",
    "set -g escape-time 10",
    "set -g focus-events on",
    "set -g default-terminal tmux-256color",
    "set -g history-limit 50000",
    "set-environment -g COLORTERM truecolor",
];

/// The shown pane's size, cursor and modes (`?`: a tmux that can't tell the cursor's shape;
/// `m+1002+1006`: the input modes on, of `INPUT_MODES`).
pub(super) const INFO: &str = "#{pane_id} #{pane_width} #{pane_height} #{history_size} \
    #{cursor_x} #{cursor_y} #{alternate_on} #{cursor_flag} \
    #{?cursor_shape,#{cursor_shape},?} \
    m#{?mouse_standard_flag,+1000,}#{?mouse_button_flag,+1002,}#{?mouse_all_flag,+1003,}\
    #{?mouse_sgr_flag,+1006,}#{?bracket_paste_flag,+2004,} #{window_id} #{session_name}";

/// The modes a program sets that the column's own input follows: mouse reports (three kinds and
/// their SGR form) and bracketed paste. (Arrow keys go to tmux by name, which knows its pane's.)
pub const INPUT_MODES: [u16; 5] = [1000, 1002, 1003, 1006, 2004];
