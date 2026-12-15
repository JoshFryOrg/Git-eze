//! Git-eze: a desktop Git client that drives the user's own `git` and `gh`. No accounts, no tokens.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod avatar;
mod git;
mod github;
mod graph;
mod josh;
mod ui;
mod updates;

use std::path::PathBuf;

fn main() {
    // Helper mode: git runs this binary as the interactive rebase's sequence editor.
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(code) = git::rebase::helper_main(&args) {
        std::process::exit(code);
    }
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    // A windowed program on Windows has no console, so `GIT_EZE_LOG_FILE` sends the log to a file
    // (`RUSTYGIT_LOG_FILE`, the name before the rename, is still read).
    let log_file = app::settings::env_with_fallback("GIT_EZE_LOG_FILE", "RUSTYGIT_LOG_FILE")
        .and_then(|p| std::fs::File::create(p).ok())
        .map(std::sync::Mutex::new);
    match log_file {
        Some(f) => tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(f)
            .init(),
        None => tracing_subscriber::fmt().with_env_filter(filter).init(),
    }

    // The program left aside by the last self-update can go now that it is not running.
    if let Ok(exe) = std::env::current_exe() {
        updates::clean_old_binary(&exe);
    }

    let initial = std::env::args_os().nth(1).map(PathBuf::from);

    gpui_kit::application()
        // The full icon catalog: the ref labels use laptop, cloud and tag icons the default bundle lacks.
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::workspace::bind_keys(cx);
            ui::app_state::init(cx);
            ui::app_state::open_initial(initial, cx);
        });
}
