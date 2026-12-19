//! The files column (the old app's native yazi): parent / current / preview panes over the
//! user's folders, yazi's keys and `~/.config/yazi/yazi.toml`; Enter opens a file in the editor
//! or a viewer column.

pub mod glyphs;
pub mod listing;
pub mod nav;
pub mod order;
pub mod panes;
pub mod preview;
pub mod row;
pub mod view;

/// yazi.toml's `scrolloff`: rows kept between the selection and the list's edge.
const SCROLLOFF: usize = 5;
