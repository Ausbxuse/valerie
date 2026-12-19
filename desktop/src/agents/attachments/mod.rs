//! Attachments: pictures, files and long pastes sent with a message, and the pictures a
//! sent message carries drawn above its bubble, opened over the window on a click.
pub mod cards;
pub mod lightbox;
pub mod model;
#[cfg(test)]
mod model_tests;
pub mod preview;
pub mod remote;
pub mod sent;
pub mod sent_chips;
pub mod sent_context;
