//! Workspaces (N3e): a named set of
//! repositories opened together, fetched together, and shown in one status overview (branch,
//! ahead and behind, changed files). Kept in the settings (`[workspaces]`); the reads run each
//! repository's own git in `Mode::Background`.

use std::path::{Path, PathBuf};

use crate::git::repo::Repo;
use crate::git::runner::Progress;
use crate::git::{CommandLog, GitError, Mode};

/// One repository's line in the overview.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RepoLine {
    pub path: PathBuf,
    /// The checked-out branch; `None` when detached.
    pub branch: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    /// Files with changes (staged, unstaged or untracked).
    pub changed: usize,
    /// It could not be read (moved, not a repository): git's words.
    pub error: Option<String>,
}

impl RepoLine {
    /// Nothing to do there: on a branch, in step with its upstream, nothing changed.
    pub fn clean(&self) -> bool {
        self.error.is_none() && self.changed == 0 && self.ahead == 0 && self.behind == 0
    }
}

/// A set's name, trimmed; empty or only spaces is refused.
pub fn clean_name(name: &str) -> Option<String> {
    let n = name.trim();
    (!n.is_empty() && n.len() <= 80).then(|| n.to_string())
}

/// The folders, each once, in the order given.
pub fn dedup(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in paths {
        let key = crate::app::hub::key(&p);
        if !out.iter().any(|o| crate::app::hub::key(o) == key) {
            out.push(p);
        }
    }
    out
}

/// One repository's line.
pub async fn line(git: &Path, path: &Path, log: &CommandLog) -> RepoLine {
    let read = async || -> Result<RepoLine, GitError> {
        let repo = Repo::open(git, path, log).await?;
        let st = repo.status().await?;
        Ok(RepoLine {
            path: path.to_path_buf(),
            branch: st.branch.head.clone(),
            upstream: st.branch.upstream.clone(),
            ahead: st.branch.ahead,
            behind: st.branch.behind,
            changed: st.files.len(),
            error: None,
        })
    };
    read().await.unwrap_or_else(|e| RepoLine {
        path: path.to_path_buf(),
        error: Some(match e {
            GitError::Failed { stderr, .. } => stderr.trim().to_string(),
            other => other.to_string(),
        }),
        ..Default::default()
    })
}

pub async fn overview(git: &Path, paths: &[PathBuf], log: &CommandLog) -> Vec<RepoLine> {
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        out.push(line(git, p, log).await);
    }
    out
}

/// Fetches every remote of each repository (`git fetch --all --prune`, a user action), one
/// after another; each one's failure is kept and the rest go on.
pub async fn fetch_all(
    git: &Path,
    paths: &[PathBuf],
    log: &CommandLog,
    dry_run: bool,
) -> Vec<(PathBuf, Result<(), String>)> {
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        let r = match Repo::open(git, p, log).await {
            Ok(mut repo) => {
                repo.git.dry_run = dry_run;
                repo.fetch_all(Mode::User, &Progress::default()).await
            }
            Err(e) => Err(e),
        };
        out.push((p.clone(), r.map_err(|e| e.to_string())));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init};

    #[test]
    fn names_are_trimmed_and_folders_kept_once() {
        assert_eq!(clean_name("  Team  ").as_deref(), Some("Team"));
        assert_eq!(clean_name("   "), None);
        let a = PathBuf::from("/x/a");
        assert_eq!(
            dedup(vec![a.clone(), PathBuf::from("/x/b"), a.clone()]).len(),
            2
        );
    }

    #[test]
    fn the_overview_reads_each_repository_and_names_a_missing_one() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        std::fs::create_dir(&a).unwrap();
        init(&a);
        std::fs::write(a.join("f"), "x").unwrap();
        git(&a, &["add", "f"]);
        git(
            &a,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@x",
                "commit",
                "-qm",
                "one",
            ],
        );
        std::fs::write(a.join("g"), "new").unwrap();
        let gone = tmp.path().join("gone");
        let log = CommandLog::default();
        let lines = overview(Path::new("git"), &[a.clone(), gone.clone()], &log).wait();
        assert_eq!(lines[0].branch.as_deref(), Some("main"));
        assert_eq!(lines[0].changed, 1);
        assert!(!lines[0].clean());
        assert!(lines[1].error.is_some());
        let fetched = fetch_all(Path::new("git"), &[a], &log, true).wait();
        assert!(
            fetched[0].1.is_ok(),
            "a dry run fetches nothing: {fetched:?}"
        );
    }
}
