//! What every command starts from: the settings file, the command log, and (for repository
//! commands) the repository, found from `--repo`, else `GIT_EZE_REPO`, else the current folder.

use std::path::{Path, PathBuf};

use super::exit;
use super::output::CliError;
use crate::app::settings::Settings;
use crate::git::{CommandLog, repo::Repo};

/// The environment variable naming the repository when `--repo` is not given.
pub const REPO_ENV: &str = "GIT_EZE_REPO";

pub struct Context {
    pub repo_arg: Option<PathBuf>,
    pub log: CommandLog,
    /// Print each command line to stderr as it runs (`--log`).
    pub echo: bool,
    pub yes: bool,
    pub dry_run: bool,
    /// `--interactive-auth`: let git prompt for a password in the terminal.
    pub interactive_auth: bool,
    /// `--json`: progress lines are not echoed to stderr.
    pub quiet_progress: bool,
}

impl Context {
    /// The settings file (`settings.toml` in `GIT_EZE_CONFIG_DIR`, else the OS config folder).
    pub fn settings_file(&self) -> Result<PathBuf, CliError> {
        Settings::file().ok_or_else(|| {
            CliError::new(
                exit::PRECONDITION,
                "no_config_dir",
                "no settings folder could be found",
            )
            .hint("set GIT_EZE_CONFIG_DIR to a folder")
        })
    }

    pub fn settings(&self) -> Result<(PathBuf, Settings), CliError> {
        let file = self.settings_file()?;
        let settings = Settings::load_from(&file);
        Ok((file, settings))
    }

    /// The folder named by `--repo`, `GIT_EZE_REPO` or the current folder.
    pub fn repo_folder(&self) -> PathBuf {
        self.repo_arg
            .clone()
            .or_else(|| std::env::var_os(REPO_ENV).map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."))
    }

    /// The repository, opened through `git` as the app opens it (so its folder is the same key
    /// the app's settings use).
    pub async fn repo(&self, settings: &Settings) -> Result<Repo, CliError> {
        let mut repo = open_repo(&settings.git(), &self.repo_folder(), &self.log).await?;
        // A write never waits on a password prompt unless asked (a credential helper still
        // answers), and a dry run records writes instead of running them.
        if !self.interactive_auth {
            repo.git
                .env
                .push(("GIT_TERMINAL_PROMPT".into(), "0".into()));
            repo.git.env.push(("GH_PROMPT_DISABLED".into(), "1".into()));
        }
        // In a hook, `git commit -a` or `git commit <file>` prepares the commit in an index of its
        // own. Asked about the current folder, that is the one meant; a repository named outright
        // is read as it is.
        if self.repo_arg.is_none()
            && std::env::var_os(REPO_ENV).is_none()
            && let Some(index) = std::env::var_os("GIT_INDEX_FILE")
        {
            repo.git.env.push(("GIT_INDEX_FILE".into(), index));
        }
        repo.git.dry_run = self.dry_run;
        Ok(repo)
    }

    /// The repository from the saved settings' git.
    pub async fn open(&self) -> Result<(Settings, Repo), CliError> {
        let (_, settings) = self.settings()?;
        let repo = self.repo(&settings).await?;
        Ok((settings, repo))
    }

    /// A destructive command goes on only with `--yes` (or as a dry run, which runs nothing);
    /// otherwise it stops with exit 3, saying what would be lost (`what`, `data`).
    pub fn confirm(
        &self,
        what: impl Into<String>,
        data: serde_json::Value,
    ) -> Result<(), CliError> {
        if self.yes || self.dry_run {
            return Ok(());
        }
        Err(CliError::new(exit::NEEDS_CONFIRM, "needs_confirm", what)
            .hint("add --yes to go ahead, or --dry-run to see the git commands")
            .with_data(data))
    }
}

/// Opens the repository containing `folder`; a folder that is not one is `not_a_repo`.
pub async fn open_repo(git: &Path, folder: &Path, log: &CommandLog) -> Result<Repo, CliError> {
    if !folder.is_dir() {
        return Err(CliError::new(
            exit::NOT_FOUND,
            "not_found",
            format!("{} is not a folder", folder.display()),
        ));
    }
    Repo::open(git, folder, log).await.map_err(|e| match e {
        crate::git::GitError::Failed { stderr, .. } => {
            let mut err = CliError::new(
                exit::NOT_FOUND,
                "not_a_repo",
                format!("{} is not inside a git repository", folder.display()),
            )
            .hint("pass --repo <path> or set GIT_EZE_REPO");
            err.stderr = Some(stderr);
            err
        }
        other => CliError::git(other),
    })
}

/// A path without Windows' `\\?\` prefix (which `canonicalize` adds and git refuses).
pub fn plain_path(p: &Path) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}
