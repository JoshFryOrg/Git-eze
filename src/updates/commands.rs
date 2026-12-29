//! How git, gh, Claude Code and Codex are updated or installed through their own channel: the exact
//! command, shown before it runs (on Linux only shown, as it needs `sudo`).

use std::path::{Path, PathBuf};

use super::release::Os;
use super::{Tool, UpdateError};
use crate::git::{CommandLog, Mode, Runner};

/// A command that updates git or gh, shown before it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCommand {
    pub program: String,
    pub args: Vec<String>,
    /// False where the app only shows it (Linux: it needs `sudo` in a terminal).
    pub runnable: bool,
}

impl UpdateCommand {
    pub fn display(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn cmd(program: &str, args: &[&str], runnable: bool) -> UpdateCommand {
    UpdateCommand {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        runnable,
    }
}

/// How git, gh, Claude Code or Codex is updated on `os` (None for the app and josh, which the app
/// installs).
pub fn update_command(tool: Tool, os: Os) -> Option<UpdateCommand> {
    Some(match (tool, os) {
        (Tool::Git, Os::Windows) => cmd("git", &["update-git-for-windows", "-y"], true),
        (Tool::Gh, Os::Windows) => cmd(
            "winget",
            &[
                "upgrade",
                "--id",
                "GitHub.cli",
                "-e",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ],
            true,
        ),
        (Tool::Git, Os::Mac) => cmd("brew", &["upgrade", "git"], true),
        (Tool::Gh, Os::Mac) => cmd("brew", &["upgrade", "gh"], true),
        (Tool::Git, Os::Linux) => cmd("sudo", &["apt", "install", "--only-upgrade", "git"], false),
        (Tool::Gh, Os::Linux) => cmd("sudo", &["apt", "install", "--only-upgrade", "gh"], false),
        (Tool::Claude, _) => cmd("claude", &["update"], true),
        (Tool::Codex, _) => cmd("codex", &["update"], true),
        _ => return None,
    })
}

/// How git or gh is installed on `os` when it is missing (the welcome's Install button; None for
/// the app and josh). The winget ids and package names are the ones git-scm.com and
/// cli.github.com give.
pub fn install_command(tool: Tool, os: Os) -> Option<UpdateCommand> {
    let winget = |id: &str| {
        cmd(
            "winget",
            &[
                "install",
                "--id",
                id,
                "-e",
                "--source",
                "winget",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ],
            true,
        )
    };
    Some(match (tool, os) {
        (Tool::Git, Os::Windows) => winget("Git.Git"),
        (Tool::Gh, Os::Windows) => winget("GitHub.cli"),
        (Tool::Git, Os::Mac) => cmd("brew", &["install", "git"], true),
        (Tool::Gh, Os::Mac) => cmd("brew", &["install", "gh"], true),
        (Tool::Git, Os::Linux) => cmd("sudo", &["apt", "install", "git"], false),
        (Tool::Gh, Os::Linux) => cmd("sudo", &["apt", "install", "gh"], false),
        _ => return None,
    })
}

/// Runs a runnable update command (logged; a user action). `git` is the configured git path, so
/// `update-git-for-windows` updates the git the app uses.
pub async fn run_update_command(
    c: &UpdateCommand,
    git: &Path,
    log: &CommandLog,
) -> Result<(), UpdateError> {
    if !c.runnable {
        return Err(UpdateError::Failed(c.display()));
    }
    let program = if c.program == "git" {
        git.to_path_buf()
    } else if c.program == "claude" {
        // `claude.cmd` on some Windows installs: the same lookup AI assistance uses.
        crate::ai::locate::claude(None).unwrap_or_else(|| PathBuf::from("claude"))
    } else if c.program == "codex" {
        crate::ai::locate::codex(None).unwrap_or_else(|| PathBuf::from("codex"))
    } else {
        PathBuf::from(&c.program)
    };
    Runner::new(program, std::env::temp_dir(), log.clone())
        .run_async(&c.args, Mode::User)
        .await
        .map(|_| ())
        .map_err(|e| UpdateError::Failed(e.to_string()))
}
