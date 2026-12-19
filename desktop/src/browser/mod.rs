//! The browser column: a web page painted by `valerie-browser` (CEF in its own process), its
//! frames drawn in a column, mouse, wheel and keys sent to it, an address field to go somewhere.
mod addr;
mod addr_el;
mod edge;
pub mod events;
mod field;
mod find;
mod firefox;
pub mod head;
mod host;
mod input;
mod keyboard;
mod keys;
pub use keys::groups;
mod launch;
pub mod links;
mod marks;
mod page;
mod places;
mod ring;
mod scripts;
mod shared;
mod strip;
mod tabs;
pub mod view;
