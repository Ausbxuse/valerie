//! Valerie desktop. A configured hub is optional. VALERIE_SERVER overrides the host file.
//! Pass an agent name to open it when it is listed.

mod agents;
mod agentterm;
mod archive;
mod asks;
mod browser;
mod calm;
mod child;
mod chrome;
mod cli;
mod client;
mod clip;
mod config;
mod connections;
mod editor;
mod empty;
mod feed;
mod files;
mod fonts;
mod git;
mod glass;
mod gpu;
mod hooks;
mod icons;
mod icons_lucide;
#[expect(dead_code, reason = "the shell wires Alt-o next")]
mod inbox;
mod inherited;
mod keys;
#[cfg(feature = "live")]
mod live;
mod local;
mod motion;
mod mover;
#[expect(dead_code, reason = "the shell wires Alt-i next")]
mod newtask;
mod oldlayout;
mod overview;
mod picker;
mod review;
mod session;
mod settings;
mod shell;
mod shim;
mod standalone;
mod status;
mod still;
mod syntax;
mod term;
mod theme;
mod to_device;
mod todo;
mod typed;
mod typing;
mod update;
mod viewers;
mod views;
mod warm;
mod watch;

use gpui::{
    App, Bounds, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, prelude::*, px,
    size,
};

use shell::view::Shell;

fn main() {
    standalone::restore_loader_path();
    shim::run_if_shim();
    cli::run_if_cli();
    inherited::reap();
    cli::launch::prepare();
    gpu::no_commit_times();
    let steering = gpu::steer();
    fonts::init_env();
    if standalone::enabled() {
        standalone::endpoint();
    }
    let wanted = std::env::args().nth(1);
    gpui_platform::application()
        .with_assets(icons::Assets)
        .run(move |cx: &mut App| {
            fonts::load(cx);
            syntax::init(cx);
            config::follow(cx);
            #[cfg(feature = "live")]
            live::follow(cx);
            keys::log::watch(cx);
            let bounds = Bounds::centered(None, size(px(1100.), px(760.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // A title is what makes Forge tile the window (it floats untitled ones); the app
                // id is mutter's wm_class, as in the desktop entry.
                titlebar: Some(TitlebarOptions {
                    title: Some("Valerie".into()),
                    ..Default::default()
                }),
                app_id: Some("valerie".into()),
                // The app draws its own edges, as the old app did: no compositor border.
                window_decorations: Some(WindowDecorations::Client),
                window_background: glass::mode().window_background(),
                ..Default::default()
            };
            let opened = cx.open_window(options, move |window, cx| {
                let shell = cx.new(|cx| Shell::new(wanted, window, cx));
                Shell::catch_strays(&shell, cx);
                cx.new(|_| shell::root::Root::new(shell))
            });
            if let Err(e) = opened {
                gpu::retry_unsteered(&steering);
                panic!("open the window: {e:#}");
            }
            cx.on_window_closed(|cx, _| cx.quit()).detach();
        });
}
