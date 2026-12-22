//! "Pull all" in a workspace: each repository's branch moves straight ahead to the one it syncs
//! with, or is left untouched with the reason. Never a merge commit, never a rebase, never a
//! stash. One implementation for the app and `workspace pull`.

use std::path::{Path, PathBuf};

use crate::git::problem::{self, Problem};
use crate::git::repo::Repo;
use crate::git::runner::Progress;
use crate::git::{CommandLog, GitError};

/// Why a repository was left as it was.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Left {
    /// A merge, rebase or the like is paused there.
    Paused,
    /// It is not on a branch.
    NoBranch,
    /// The branch syncs with no other, or with one that is gone.
    NoUpstream,
    /// Both sides have commits of their own.
    Diverged { ahead: u32, behind: u32 },
    /// Uncommitted changes would be overwritten.
    Changes,
    /// Git (or the network) refused: its words.
    Failed(String),
}

impl Left {
    /// The command line's stable word for it.
    pub fn code(&self) -> &'static str {
        match self {
            Left::Paused => "in_progress",
            Left::NoBranch => "detached",
            Left::NoUpstream => "no_upstream",
            Left::Diverged { .. } => "diverged",
            Left::Changes => "local_changes",
            Left::Failed(_) => "failed",
        }
    }

    /// Git's own words, for a failure.
    pub fn detail(&self) -> Option<&str> {
        match self {
            Left::Failed(why) => Some(why),
            _ => None,
        }
    }
}

/// What happened to one repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaughtUp {
    /// The branch took this many commits.
    Moved(u32),
    /// Nothing new to take.
    Already,
    Left(Left),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub result: CaughtUp,
}

fn failed(e: GitError) -> Left {
    match e {
        GitError::Failed { stderr, .. }
            if problem::classify(&stderr) == Some(Problem::LocalChanges) =>
        {
            Left::Changes
        }
        GitError::Failed { stderr, .. } if !stderr.trim().is_empty() => {
            Left::Failed(stderr.trim().to_string())
        }
        other => Left::Failed(other.to_string()),
    }
}

/// One repository: checked first (nothing is fetched for one that cannot move), then fetched,
/// then moved straight ahead.
async fn one(repo: &Repo, branch: &mut Option<String>) -> Result<CaughtUp, Left> {
    if repo.in_progress().await.map_err(failed)?.is_some() {
        return Err(Left::Paused);
    }
    let on = repo.status().await.map_err(failed)?.branch;
    *branch = on.head.clone();
    if on.head.is_none() {
        return Err(Left::NoBranch);
    }
    if on.upstream.is_none() {
        return Err(Left::NoUpstream);
    }
    repo.fetch_upstream(&Progress::default())
        .await
        .map_err(failed)?;
    if !repo.has_upstream_commit().await {
        return Err(Left::NoUpstream);
    }
    let now = repo.status().await.map_err(failed)?.branch;
    match (now.ahead, now.behind) {
        (_, 0) => Ok(CaughtUp::Already),
        (0, behind) => {
            repo.catch_up().await.map_err(failed)?;
            Ok(CaughtUp::Moved(behind))
        }
        (ahead, behind) => Err(Left::Diverged { ahead, behind }),
    }
}

/// Catches up each repository in turn; one that is left or fails never stops the rest. With
/// `dry_run` nothing is fetched or moved, and the answer goes by the last fetch.
pub async fn all(git: &Path, paths: &[PathBuf], log: &CommandLog, dry_run: bool) -> Vec<Line> {
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let mut branch = None;
        let result = match Repo::open(git, path, log).await {
            Ok(mut repo) => {
                repo.git.dry_run = dry_run;
                one(&repo, &mut branch).await
            }
            Err(e) => Err(failed(e)),
        };
        out.push(Line {
            path: path.clone(),
            branch,
            result: result.unwrap_or_else(CaughtUp::Left),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init};

    /// An origin two commits ahead of the clones made of it.
    fn origin(tmp: &Path) {
        let dir = tmp.join("origin");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        commit(&dir, "a.txt", "one\n");
    }

    fn commit(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", file]);
        git(dir, &["commit", "-q", "-m", text.trim()]);
    }

    fn clone(tmp: &Path, name: &str) -> PathBuf {
        git(tmp, &["clone", "-q", "origin", name]);
        let dir = tmp.join(name);
        git(&dir, &["config", "user.name", "Alice Smith"]);
        git(&dir, &["config", "user.email", "alice@example.com"]);
        dir
    }

    fn head(dir: &Path) -> String {
        git(dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    #[test]
    fn each_repository_moves_straight_ahead_or_is_left_untouched() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path();
        origin(t);
        let names = ["behind", "own", "dirty", "aside", "away", "lone", "paused"];
        let dirs: Vec<PathBuf> = names.iter().map(|n| clone(t, n)).collect();
        let [behind, own, dirty, aside, away, lone, paused] = &dirs[..] else {
            unreachable!()
        };
        commit(own, "b.txt", "mine\n");
        std::fs::write(dirty.join("a.txt"), "not saved\n").unwrap();
        std::fs::write(aside.join("other.txt"), "in nobody's way\n").unwrap();
        // Settings that would turn a plain pull into a rebase, or stash the changes.
        for d in [own, dirty] {
            git(d, &["config", "pull.rebase", "true"]);
            git(d, &["config", "merge.autoStash", "true"]);
        }
        git(away, &["checkout", "-q", "--detach"]);
        git(lone, &["checkout", "-q", "-b", "new"]);
        std::fs::write(paused.join(".git/MERGE_HEAD"), head(paused)).unwrap();
        commit(&t.join("origin"), "a.txt", "two\n");
        commit(&t.join("origin"), "a.txt", "three\n");
        let before: Vec<String> = dirs.iter().map(|d| head(d)).collect();
        let gone = t.join("gone");
        let mut paths = dirs.clone();
        paths.push(gone);

        let log = CommandLog::default();
        let git_exe = Path::new("git");
        let dry = all(git_exe, &paths, &log, true).wait();
        assert_eq!(dry[0].result, CaughtUp::Already, "goes by the last fetch");
        assert_eq!(head(behind), before[0]);

        let lines = all(git_exe, &paths, &log, false).wait();
        let results: Vec<&CaughtUp> = lines.iter().map(|l| &l.result).collect();
        assert_eq!(results[0], &CaughtUp::Moved(2));
        let diverged = Left::Diverged {
            ahead: 1,
            behind: 2,
        };
        assert_eq!(results[1], &CaughtUp::Left(diverged));
        assert_eq!(results[2], &CaughtUp::Left(Left::Changes));
        assert_eq!(results[3], &CaughtUp::Moved(2), "unrelated changes stay");
        assert_eq!(results[4], &CaughtUp::Left(Left::NoBranch));
        assert_eq!(results[5], &CaughtUp::Left(Left::NoUpstream));
        assert_eq!(results[6], &CaughtUp::Left(Left::Paused));
        assert!(matches!(results[7], CaughtUp::Left(Left::Failed(_))));
        assert_eq!(lines[1].branch.as_deref(), Some("main"));

        assert_eq!(head(behind), head(&t.join("origin")));
        for i in [1, 2, 4, 5, 6] {
            assert_eq!(head(&dirs[i]), before[i], "{} is untouched", names[i]);
        }
        let read = |d: &Path, f: &str| std::fs::read_to_string(d.join(f)).unwrap();
        assert_eq!(read(dirty, "a.txt"), "not saved\n");
        assert_eq!(read(aside, "other.txt"), "in nobody's way\n");
        assert_eq!(git(dirty, &["stash", "list"]), "");
        let again = all(git_exe, &paths[..1], &log, false).wait();
        assert_eq!(again[0].result, CaughtUp::Already);
    }

    /// The branch it synced with was deleted on the server.
    #[test]
    fn a_branch_whose_other_side_is_gone_is_left() {
        let tmp = tempfile::tempdir().unwrap();
        let t = tmp.path();
        origin(t);
        git(&t.join("origin"), &["branch", "topic"]);
        let dir = clone(t, "c");
        git(&dir, &["checkout", "-q", "topic"]);
        git(&t.join("origin"), &["branch", "-D", "topic"]);
        git(&dir, &["fetch", "-q", "--prune"]);
        let lines = all(Path::new("git"), &[dir], &CommandLog::default(), false).wait();
        assert!(matches!(&lines[0].result, CaughtUp::Left(_)), "{lines:?}");
    }
}
