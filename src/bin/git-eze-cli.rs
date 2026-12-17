//! `git-eze-cli`: Git-eze's command line. A console program on every OS, so a terminal sees its
//! output and its exit code; the code is `git_eze::cli`, shared with the app.

fn main() {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // git runs whichever Git-eze program started an interactive rebase as its sequence editor.
    if let Some(code) = git_eze::git::rebase::helper_main(&args) {
        std::process::exit(code);
    }
    std::process::exit(git_eze::cli::main_threaded(args));
}
