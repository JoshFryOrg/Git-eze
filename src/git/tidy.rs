//! Tidying up after a merge (maintainer, 2026-12-31): once a branch's pull request is merged, go
//! to the branch it was merged into, bring that up to date, and take the merged branch and its
//! worktree away. [`Repo::tidy_plan`] looks first and refuses whenever anything would be lost.

use std::path::{Path, PathBuf};

use super::refs::{RefKind, split_remote};
use super::repo::Repo;
use super::runner::Progress;
use super::worktree::{self, Worktree};
use super::{GitError, Mode};

/// Branches that outlive a merge: one merged elsewhere (a release) is never offered for deletion.
const LONG_LIVED: [&str; 9] = [
    "main",
    "master",
    "develop",
    "development",
    "dev",
    "trunk",
    "staging",
    "uat",
    "production",
];

/// Whether `branch` is one people keep: a usual name, or the repository's default.
pub fn is_long_lived(branch: &str, default: Option<&str>) -> bool {
    LONG_LIVED.contains(&branch) || default == Some(branch)
}

/// A merged pull request whose branch is here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Merged {
    pub number: u64,
    pub branch: String,
    /// The branch it was merged into.
    pub base: String,
    /// The last commit that was merged.
    pub head: String,
}

/// What tidying up will do, worked out before asking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub merged: Merged,
    /// The repository's main folder, where git runs: a folder cannot remove itself.
    pub main: PathBuf,
    /// The branch's own worktree, to remove.
    pub worktree: Option<PathBuf>,
    /// The branch is checked out in the main folder, which moves to the base.
    pub switch: bool,
    /// Its copy still on the server, to delete.
    pub remote: Option<ServerCopy>,
}

/// A branch on a server, at the commit found to be merged. Only that commit may be deleted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerCopy {
    pub remote: String,
    pub branch: String,
    pub tip: String,
}

/// Why nothing is touched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// Its folder has this many uncommitted files.
    Changes(usize),
    /// Commits made after the merge, or never pushed.
    Commits,
    /// The base is open in another worktree, so this folder cannot switch to it.
    BaseElsewhere,
    /// The branch is not here any more.
    Gone,
    /// Its worktree is locked, or otherwise not to be removed: git's or the app's words.
    Folder(String),
}

/// What was done, beyond what was asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tidied {
    /// The base could not simply move ahead, and was left where it was.
    pub base_left: bool,
    /// Its copy on the server stayed: somebody pushed to it, or the server refused.
    pub remote_left: bool,
}

impl Repo {
    /// This repository's git, run in `folder` (another of its worktrees).
    fn in_folder(&self, folder: &Path) -> Repo {
        let mut there = self.clone();
        there.root = folder.to_path_buf();
        there.git.dir = folder.to_path_buf();
        there
    }

    /// Whether every commit of `tip` is part of what was merged up to `head`.
    async fn all_merged(&self, tip: &str, head: &str) -> bool {
        let args = ["merge-base", "--is-ancestor", tip, head];
        tip == head || self.git.run_async(args, Mode::Background).await.is_ok()
    }

    /// Looks at what tidying up after `merged` would touch.
    pub async fn tidy_plan(&self, merged: &Merged) -> Result<Result<Plan, Stop>, GitError> {
        let (refs, worktrees) = (self.refs().await?, self.worktrees().await?);
        let remotes = self.remotes().await?;
        let branch = refs
            .iter()
            .find(|r| r.kind == RefKind::Branch && r.name == merged.branch);
        let (Some(branch), Some(main)) = (branch, worktrees.first()) else {
            return Ok(Err(Stop::Gone));
        };
        if !self.all_merged(&branch.target, &merged.head).await {
            return Ok(Err(Stop::Commits));
        }
        let holds = |w: &&Worktree, name: &str| w.branch.as_deref() == Some(name);
        let holder = worktrees.iter().find(|w| holds(w, &merged.branch));
        if let Some(w) = holder {
            let changes = self.worktree_changes(&w.path).await?;
            if changes > 0 {
                return Ok(Err(Stop::Changes(changes)));
            }
        }
        let switch = holder.is_some_and(|w| worktree::is_main(&worktrees, w));
        if switch && worktrees.iter().any(|w| holds(&w, &merged.base)) {
            return Ok(Err(Stop::BaseElsewhere));
        }
        let folder = holder.filter(|_| !switch).map(|w| w.path.clone());
        if let Some(path) = &folder
            && let Some(why) = self.in_folder(&main.path).remove_refusal(path).await?
        {
            return Ok(Err(Stop::Folder(why)));
        }
        // Its copy on the server goes too, but only when nobody has added to it since, and only
        // under its own name: one that syncs with another branch says nothing about that one.
        let copy = branch
            .upstream
            .as_deref()
            .and_then(|up| Some((up, split_remote(up, &remotes)?)))
            .filter(|(_, (_, name))| *name == merged.branch)
            .and_then(|(up, at)| {
                let there = refs
                    .iter()
                    .find(|r| r.kind == RefKind::Remote && r.name == up)?;
                Some((there.target.clone(), at))
            });
        let remote = match copy {
            Some((tip, (r, b))) if self.all_merged(&tip, &merged.head).await => Some(ServerCopy {
                remote: r.to_string(),
                branch: b.to_string(),
                tip,
            }),
            _ => None,
        };
        Ok(Ok(Plan {
            merged: merged.clone(),
            main: main.path.clone(),
            worktree: folder,
            switch,
            remote,
        }))
    }

    /// Carries `plan` out, reading the server and looking again first: work may have been done here
    /// or pushed there since it was made. The branch goes last, after its backup ref, so a failure
    /// on the way leaves it.
    pub async fn tidy(&self, plan: &Plan, progress: &Progress) -> Result<Tidied, GitError> {
        let main = self.in_folder(&plan.main);
        main.fetch_all(Mode::User, progress).await?;
        let now = match main.tidy_plan(&plan.merged).await? {
            Ok(now) if now.worktree == plan.worktree && now.switch == plan.switch => now,
            _ => {
                return Err(GitError::Other(
                    "something changed in the branch since you were asked, so nothing was touched"
                        .into(),
                ));
            }
        };
        let (branch, base) = (&plan.merged.branch, &plan.merged.base);
        if plan.switch {
            main.git
                .run_async(["switch", "--end-of-options", base], Mode::User)
                .await?;
        }
        let base_left = main.move_base(base).await?;
        if let Some(path) = &plan.worktree {
            main.remove_worktree(path, false).await?;
        }
        // Read before the branch goes: afterwards nothing says where it synced.
        let copy = now.remote.filter(|_| plan.remote.is_some());
        // `-D`: a squashed or rebased merge never looks merged to git; `tidy_plan` checked.
        main.delete_branch(branch, true).await?;
        // Asked about and there a moment ago, but kept if anything has changed: the rest is done.
        let remote_left = match copy {
            Some(copy) => main.delete_copy(&copy, progress).await.is_err(),
            None => plan.remote.is_some() && main.has_copy(plan).await?,
        };
        Ok(Tidied {
            base_left,
            remote_left,
        })
    }

    /// Whether the branch `plan` said would go is still on the server, as last fetched.
    async fn has_copy(&self, plan: &Plan) -> Result<bool, GitError> {
        let Some(copy) = &plan.remote else {
            return Ok(false);
        };
        let full = format!("{}/{}", copy.remote, copy.branch);
        let refs = self.refs().await?;
        Ok(refs
            .iter()
            .any(|r| r.kind == RefKind::Remote && r.name == full))
    }

    /// Deletes a branch on its server, only while it is at the commit that was checked. That id is
    /// carried here, never read again: any fetch in between moves what is known locally, and the
    /// server would then be told to delete work nobody looked at.
    async fn delete_copy(&self, copy: &ServerCopy, progress: &Progress) -> Result<(), GitError> {
        let ServerCopy {
            remote,
            branch,
            tip,
        } = copy;
        let kept = format!("remotes/{remote}/{branch}");
        self.backup("delete-remote-branch", tip, &kept).await?;
        let args = [
            "push".to_string(),
            "--progress".into(),
            format!("--force-with-lease=refs/heads/{branch}:{tip}"),
            "--end-of-options".into(),
            remote.clone(),
            format!(":refs/heads/{branch}"),
        ];
        self.git
            .run_streaming_async(args, Mode::User, progress)
            .await
            .map(|_| ())
    }

    /// Moves `base` ahead to its copy on the server wherever it is checked out, if at all. Says
    /// whether it had to be left (it has work of its own, or uncommitted changes in the way).
    async fn move_base(&self, base: &str) -> Result<bool, GitError> {
        let refs = self.refs().await?;
        let Some(local) = refs
            .iter()
            .find(|r| r.kind == RefKind::Branch && r.name == base)
        else {
            return Ok(false);
        };
        let Some(up) = local.upstream.as_deref().filter(|_| !local.gone) else {
            return Ok(false);
        };
        if local.behind == 0 {
            return Ok(false);
        }
        let holder = (self.worktrees().await?)
            .into_iter()
            .find(|w| w.branch.as_deref() == Some(base));
        let moved = match holder {
            Some(w) => self.in_folder(&w.path).fast_forward_to(up).await,
            None => {
                let full = format!("refs/remotes/{up}");
                self.catch_up_branch(base, &full).await
            }
        };
        Ok(moved.is_err())
    }
}

#[cfg(test)]
mod tests;
