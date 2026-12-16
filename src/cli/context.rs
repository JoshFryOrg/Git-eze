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
    pub fn repo(&self, settings: &Settings) -> Result<Repo, CliError> {
        open_repo(&settings.git(), &self.repo_folder(), &self.log)
    }
}

/// Opens the repository containing `folder`; a folder that is not one is `not_a_repo`.
pub fn open_repo(git: &Path, folder: &Path, log: &CommandLog) -> Result<Repo, CliError> {
    if !folder.is_dir() {
        return Err(CliError::new(
            exit::NOT_FOUND,
            "not_found",
            format!("{} is not a folder", folder.display()),
        ));
    }
    Repo::open(git, folder, log).map_err(|e| match e {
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
