//! Starting a repository: `git init`, its first branch and its first commit.

use std::path::Path;

use super::MessageFile;
use crate::git::GitError;
use crate::git::runner::{CommandLog, Mode, Runner};

/// The first branch name a new repository gets: `main`, unless the user chose another in their
/// own git settings. The computer-wide settings are not asked: Git for Windows' installer writes
/// `master` there for everyone (maintainer, 2026-12-31: "we should default to main"). `--includes`:
/// asked for one file, git otherwise skips the files it includes.
pub async fn default_initial_branch(git: &Path, log: &CommandLog) -> String {
    let runner = Runner::new(git, std::env::temp_dir(), log.clone());
    runner
        .run_async(
            [
                "config",
                "--global",
                "--includes",
                "--get",
                "init.defaultBranch",
            ],
            Mode::Background,
        )
        .await
        .ok()
        .map(|out| String::from_utf8_lossy(&out).trim().to_string())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "main".to_string())
}

/// Whether `dir` holds anything besides a `.git` folder (a first commit is then offered).
pub fn has_files(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().any(|e| e.file_name() != ".git"))
        .unwrap_or(false)
}

/// Makes `dir` (created when missing) a new repository on `branch`, with the user's `git init`.
pub async fn init_repo(
    git: &Path,
    dir: &Path,
    branch: &str,
    log: &CommandLog,
) -> Result<(), GitError> {
    let branch = branch.trim();
    if branch.is_empty() || branch.starts_with('-') {
        return Err(GitError::Other(format!("{branch:?} is not a branch name")));
    }
    // Never a repository inside another one (a home folder that is itself a repository, say):
    // `git init` there would quietly nest, and the outer one would see it as untracked files.
    // A folder still to be made is checked from its nearest existing parent. A folder the
    // enclosing repository ignores is allowed (maintainer's decision, 2026-12-16): the outer
    // one never sees it, so nothing nests visibly. `git check-ignore` works for a path that
    // does not exist yet.
    let probe = dir.ancestors().find(|a| a.is_dir());
    if let Some(probe) = probe
        && let Ok(out) = Runner::new(git, probe, log.clone())
            .run_async(["rev-parse", "--show-toplevel"], Mode::Background)
            .await
    {
        let top = String::from_utf8_lossy(&out).trim().to_string();
        let target = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
        let ignored = Runner::new(git, Path::new(&top), log.clone())
            .run_async(
                vec![
                    "check-ignore".to_string(),
                    "-q".to_string(),
                    "--".to_string(),
                    target.to_string_lossy().into_owned(),
                ],
                Mode::Background,
            )
            .await
            .is_ok();
        if !ignored {
            return Err(GitError::Other(format!(
                "{} is already inside the repository at {top}. Choose a folder outside it.",
                dir.display()
            )));
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| GitError::Other(e.to_string()))?;
    Runner::new(git, dir, log.clone())
        .run_async(["init", "-b", branch], Mode::User)
        .await
        .map(|_| ())
}

/// Gives an empty new repository a `README.md` with its name, and a first commit, so it has a
/// branch to work from and to push (maintainer, 2026-12-31).
pub async fn start_with_readme(
    git: &Path,
    dir: &Path,
    message: &str,
    log: &CommandLog,
) -> Result<(), GitError> {
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned());
    let text = format!("# {}\n", name.unwrap_or_default());
    std::fs::write(dir.join("README.md"), text).map_err(|e| GitError::Other(e.to_string()))?;
    first_commit(git, dir, message, log).await
}

/// The first commit of a new repository: every file in it, with `message`.
pub async fn first_commit(
    git: &Path,
    dir: &Path,
    message: &str,
    log: &CommandLog,
) -> Result<(), GitError> {
    let runner = Runner::new(git, dir, log.clone());
    runner
        .run_async(["add", "--all", "--", "."], Mode::User)
        .await?;
    let file = MessageFile::new(message).map_err(|e| GitError::Other(e.to_string()))?;
    runner
        .run_async(
            vec![
                "commit".to_string(),
                "-F".to_string(),
                file.path.to_string_lossy().into_owned(),
            ],
            Mode::User,
        )
        .await
        .map(|_| ())
}
