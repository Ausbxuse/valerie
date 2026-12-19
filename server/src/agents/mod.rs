//! The agents feature: list the running Claude Code agents, stream a conversation, send to it,
//! answer its questions and interrupt it.

pub mod answer;
pub mod ask;
pub mod background;
pub mod branch;
pub mod codex;
pub mod convo;
pub mod diff;
pub mod earlier;
pub mod follow;
pub mod glance;
pub mod images;
pub mod interrupt;
pub mod launch;
pub mod list;
pub mod model;
pub mod move_window;
pub mod news;
pub mod pane;
pub mod past;
pub mod plan;
pub mod queue;
pub mod recent;
pub mod rename;
pub mod revert;
pub mod rewind;
pub mod screen_walk;
pub mod send;
pub mod shell_output;
pub mod shells;
pub mod subagents;
pub mod terminal;
pub mod tmux;
pub mod tools;
pub mod transcript;
pub mod turns;
mod windows;

/// Every agent's routes (on this machine; `/hosts/{name}/…` too).
pub fn routes() -> axum::Router<crate::AppState> {
    use axum::routing::{get, post};
    use valerie_proto::routes;
    axum::Router::new()
        .route(routes::AGENTS, get(list::stream))
        .route(routes::STREAM, get(convo::stream))
        .route(routes::SEND, post(send::send))
        .route(routes::IMAGES, post(images::upload).layer(images_limit()))
        .route(routes::IMAGE, get(images::image))
        .route(routes::ANSWER, post(answer::answer))
        .route(routes::INTERRUPT, post(answer::interrupt))
        .route(routes::REVERT, post(revert::revert))
        .route(routes::LINE, post(revert::line))
        .route(routes::EDIT, post(rewind::edit))
        .route(routes::PANE, get(pane::pane_at))
        .route(routes::TERMINAL, get(terminal::terminal))
        .route(routes::KEYS, post(terminal::keys))
        .route(routes::EARLIER, get(earlier::earlier))
        .route(routes::RENAME, post(rename::rename))
        .route(routes::MOVE, post(move_window::move_window))
        .route(routes::MODEL, get(model::get).post(model::set))
        .route(routes::PROJECTS, get(launch::projects))
        .route(routes::LAUNCH, post(launch::launch))
        .route(routes::PAST, get(past::past))
        .route(routes::PAST_ONE, get(past::past_one))
        .route(routes::SHELL_OUTPUT, get(shell_output::stream))
}
/// An upload body up to the largest image kept (axum's default is 2 MB).
fn images_limit() -> axum::extract::DefaultBodyLimit {
    axum::extract::DefaultBodyLimit::max(valerie_proto::images::IMAGE_MAX)
}
