//! Git-eze: a desktop Git client that drives the user's own `git` and `gh`. No accounts, no tokens.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

use git_eze::{app, cli, git, logging, ui, updates};
use tracing_subscriber::filter::filter_fn;
use tracing_subscriber::prelude::*;

fn main() {
    // Helper mode: git runs this binary as the interactive rebase's sequence editor.
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    if let Some(code) = updates::finish::helper_main(&args) {
        std::process::exit(code);
    }
    if let Some(code) = git::rebase::helper_main(&args) {
        std::process::exit(code);
    }
    // `git-eze <command> ...` is the command line (a folder of the same name still opens).
    if cli::is_cli_call(&args) {
        std::process::exit(run_cli(args));
    }
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn"));
    // A windowed program on Windows has no console, so `GIT_EZE_LOG_FILE` sends the log to a file
    let log_file = app::settings::env_var("GIT_EZE_LOG_FILE")
        .and_then(|p| std::fs::File::create(p).ok())
        .map(std::sync::Mutex::new);
    match log_file {
        Some(f) => tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_ansi(false)
            .with_writer(f)
            .finish()
            .with(filter_fn(logging::allowed))
            .init(),
        None => tracing_subscriber::fmt()
            .with_env_filter(filter)
            .finish()
            .with(filter_fn(logging::allowed))
            .init(),
    }

    // The program left aside by the last self-update can go now that it is not running.
    if let Ok(exe) = std::env::current_exe() {
        updates::clean_old_binary(&exe);
    }

    // A shell in the built-in terminal takes these over from the app, and git there would work on
    // another repository than its folder's.
    for name in git::runner::REPO_VARS {
        // SAFETY: nothing else runs yet that could read or change the environment.
        unsafe { std::env::remove_var(name) };
    }

    let initial = std::env::args_os().nth(1).map(PathBuf::from);

    // One app per data folder: when one is already running, it opens the repository (or a new
    // window) and this start ends there, so two processes never fight over the settings and
    // session files.
    if hand_over(initial.as_deref()) {
        return;
    }

    gpui_kit::application()
        .with_assets(ui::app_icons::AppIcons)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::tab::bind_keys(cx);
            ui::app_state::init(cx);
            ui::remote::start(cx);
            ui::app_state::open_initial(initial, cx);
        });
}

/// Asks a running app to open `initial` (or a new window); true when one did.
fn hand_over(initial: Option<&std::path::Path>) -> bool {
    use git_eze::control::{Request, client};
    let Some(data) = app::settings::data_dir() else {
        return false;
    };
    // The repository's top folder, as the app keys its tabs (a subfolder opens its repository).
    let path = initial.map(|p| {
        let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        cli::context::plain_path(&p)
    });
    let request = match path {
        Some(p) if git_eze::control::is_repo_folder(&p) => Request::TabOpen {
            path: p,
            window: None,
        },
        // A folder that is not a repository's top: a new window, which says why it cannot open.
        Some(_) => return false,
        None => Request::WindowNew { path: None },
    };
    client::send(&data, request).is_ok()
}

/// A windowed program on Windows has no console to print to and the terminal does not wait for
/// it, so the command line runs as the console program beside it, with its exit code passed on.
#[cfg(all(windows, not(debug_assertions)))]
fn run_cli(args: Vec<std::ffi::OsString>) -> i32 {
    let exe = std::env::current_exe()
        .ok()
        .map(|e| e.with_file_name(format!("{}{}", cli::BIN, std::env::consts::EXE_SUFFIX)));
    match exe.filter(|e| e.is_file()) {
        Some(exe) => std::process::Command::new(exe)
            .args(&args[1..])
            .status()
            .ok()
            .and_then(|s| s.code())
            .unwrap_or(cli::exit::REFUSED),
        None => cli::main_threaded(args),
    }
}

#[cfg(not(all(windows, not(debug_assertions))))]
fn run_cli(args: Vec<std::ffi::OsString>) -> i32 {
    cli::main_threaded(args)
}
