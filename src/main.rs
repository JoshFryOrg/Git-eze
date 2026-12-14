//! RustyGit: a desktop Git client that drives the user's own `git` and `gh`. No accounts, no tokens.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod avatar;
mod git;
mod github;
mod graph;
mod ui;

use std::path::PathBuf;

use gpui_kit::*;

use ui::workspace::Workspace;

fn main() {
    // Helper mode: git runs this binary as the interactive rebase's sequence editor.
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(code) = git::rebase::helper_main(&args) {
        std::process::exit(code);
    }
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .init();

    let initial = std::env::args_os().nth(1).map(PathBuf::from);

    gpui_kit::application()
        // The full icon catalog: the ref labels use laptop, cloud and tag icons the default bundle lacks.
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::workspace::bind_keys(cx);
            let mode = match app::settings::Settings::load().theme {
                app::settings::ThemeChoice::Dark => gpui_kit::component::ThemeMode::Dark,
                app::settings::ThemeChoice::Light => gpui_kit::component::ThemeMode::Light,
            };
            gpui_kit::component::Theme::change(mode, None, cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(None, size(px(1280.), px(800.)), cx)),
                titlebar: Some(TitlebarOptions {
                    title: Some(ui::strings::APP_NAME.into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| Workspace::new(initial, window, cx))
            })
            .detach_and_log_err(cx);
        });
}
