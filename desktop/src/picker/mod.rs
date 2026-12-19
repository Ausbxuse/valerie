//! The picker: go to anything (Alt-p: columns, agents, files, actions; `>` `@` `#` `/` `*` `%`
//! narrow it), the command palette (Ctrl-Shift-p), and the agent navigator (Alt-').
pub mod about;
pub mod actions;
pub mod arrive;
pub mod chat;
pub mod chat_view;
pub mod described;
pub mod emoji;
mod file_preview;
pub mod files;
pub mod find;
#[cfg(test)]
mod find_tests;
pub mod git;
pub mod git_diff;
pub mod grep;
pub mod hosts;
pub mod item;
pub mod kind;
mod marks;
pub mod mode;
pub mod narrow;
pub mod nav;
#[cfg(test)]
mod nav_tests;
pub mod nav_view;
pub mod nvim;
pub mod past;
pub mod rank;
pub mod recent;
pub mod recent_files;
pub mod rows;
pub mod sheet;
pub mod state;
#[cfg(test)]
mod state_tests;
pub mod view;
pub mod view_git;
pub mod view_grep;
pub mod view_nvim;
pub mod view_past;
pub mod winfield;
