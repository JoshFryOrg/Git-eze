//! Switching branches with uncommitted changes about. Git carries changes along by itself unless
//! the switch would overwrite one, and then refuses. [`Repo::switch_to`] reports that refusal as
//! [`Switched::Blocked`], having changed nothing, so the app can ask; asked again it brings the
//! changes along through a stash, or leaves them in one.

use super::problem::{Problem, classify};
use super::repo::Repo;
use super::{GitError, Mode};

/// Where to switch to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum To {
    Branch(String),
    /// A remote branch (`origin/x`), through the local one that follows it, made when missing.
    Remote {
        remote: String,
        local: String,
    },
    /// A local branch that is only behind `remote`: switched to, then caught up.
    CatchUp {
        remote: String,
        local: String,
    },
    /// A commit, with a detached HEAD.
    Commit(String),
}

/// What happens to the uncommitted changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Changes {
    /// Git's own way: carried along where it can, otherwise [`Switched::Blocked`].
    AsGitDoes,
    /// Stashed under this message, then put back on the other side.
    Bring(String),
    /// Stashed under this message and left there.
    Leave(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Switched {
    Done,
    /// Uncommitted changes are in the way. Nothing changed.
    Blocked,
    /// Switched, but the changes did not all fit there: they are still in the newest stash.
    Clashed,
}

fn in_the_way(e: &GitError) -> bool {
    matches!(e, GitError::Failed { stderr, .. } if classify(stderr) == Some(Problem::LocalChanges))
}

impl Repo {
    pub async fn switch_to(&self, to: &To, changes: &Changes) -> Result<Switched, GitError> {
        let (message, bring) = match changes {
            Changes::AsGitDoes => {
                return match self.switch_plainly(to).await {
                    Ok(()) => Ok(Switched::Done),
                    Err(e) if in_the_way(&e) => Ok(Switched::Blocked),
                    Err(e) => Err(e),
                };
            }
            Changes::Bring(m) => (m, true),
            Changes::Leave(m) => (m, false),
        };
        let before = self.newest_stash().await;
        self.stash_push(message, true).await?;
        // Nothing to stash makes no stash, and an older one must not be popped for it.
        let stash = self
            .newest_stash()
            .await
            .filter(|s| before.as_ref() != Some(s));
        if let Err(e) = self.switch_plainly(to).await {
            if let Some(id) = &stash
                && !self.put_stash_back(id).await?
            {
                let why = match e {
                    GitError::Failed { stderr, .. } => stderr,
                    e => e.to_string(),
                };
                return Err(GitError::Other(format!(
                    "{why}\nYour changes are safe in the newest stash."
                )));
            }
            return Err(e);
        }
        match stash {
            Some(id) if bring && !self.put_stash_back(&id).await? => Ok(Switched::Clashed),
            _ => Ok(Switched::Done),
        }
    }

    async fn switch_plainly(&self, to: &To) -> Result<(), GitError> {
        match to {
            To::Branch(name) => self.checkout_branch(name).await,
            To::Remote { remote, local } => self.checkout_remote(remote, local).await,
            To::Commit(id) => self.checkout_detached(id).await,
            To::CatchUp { remote, local } => {
                let from = self.status().await?.branch;
                self.checkout_branch(local).await?;
                let caught_up = self.fast_forward_to(remote).await;
                // Blocked half way: back to where the user was, so nothing has changed.
                if caught_up.as_ref().is_err_and(in_the_way) {
                    match (from.head, from.oid) {
                        (Some(b), _) if b != *local => self.checkout_branch(&b).await?,
                        (None, Some(id)) => self.checkout_detached(&id).await?,
                        _ => {}
                    }
                }
                caught_up
            }
        }
    }

    async fn newest_stash(&self) -> Option<String> {
        let args = ["rev-parse", "--verify", "--quiet", "refs/stash"];
        let out = self.git.run_async(args, Mode::Background).await.ok()?;
        Some(String::from_utf8_lossy(&out).trim().to_string())
    }

    /// Pops the stash `id`, staged files staged again where that works. False when it did not all
    /// fit: git then keeps the stash. Found by id, as other worktrees share the list.
    async fn put_stash_back(&self, id: &str) -> Result<bool, GitError> {
        let all = self.stashes().await?;
        let Some(stash) = all.iter().find(|s| s.id == id) else {
            return Ok(false);
        };
        let at = stash.selector.as_str();
        let pop = ["stash", "pop", "-q", "--index", at];
        if self.git.run_async(pop, Mode::User).await.is_ok() {
            return Ok(true);
        }
        // `--index` that can't restore the staging refuses before touching a file.
        Ok(self.stash_pop(at).await.is_ok())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn write(dir: &Path, p: &str, t: &str) {
        std::fs::write(dir.join(p), t).unwrap();
    }

    fn read(dir: &Path, p: &str) -> String {
        std::fs::read_to_string(dir.join(p)).unwrap()
    }

    /// `main` and `other` differ in the first line of `t` (ten lines) and in `u`.
    fn two_branches(dir: &Path) -> Repo {
        init(dir);
        let body = "2\n3\n4\n5\n6\n7\n8\n9\nend\n";
        write(dir, "t", &format!("one\n{body}"));
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "one"]);
        git(dir, &["switch", "-q", "-c", "other"]);
        write(dir, "t", &format!("other\n{body}"));
        write(dir, "u", "theirs\n");
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "two"]);
        git(dir, &["switch", "-q", "main"]);
        user_repo(dir)
    }

    fn head(dir: &Path) -> String {
        git(dir, &["branch", "--show-current"]).trim().to_string()
    }

    fn stashes(dir: &Path) -> usize {
        git(dir, &["stash", "list"]).lines().count()
    }

    const OTHER: fn() -> To = || To::Branch("other".into());

    #[test]
    fn a_blocked_switch_changes_nothing_then_brings_the_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let repo = two_branches(dir);
        let edited = read(dir, "t").replace("end", "mine");
        write(dir, "t", &edited);
        write(dir, "staged", "s\n");
        git(dir, &["add", "staged"]);
        write(dir, "new", "n\n");
        let got = repo.switch_to(&OTHER(), &Changes::AsGitDoes).wait();
        assert_eq!(got.unwrap(), Switched::Blocked);
        assert_eq!((head(dir).as_str(), stashes(dir)), ("main", 0));
        assert_eq!(read(dir, "t"), edited);

        let bring = Changes::Bring("moving".into());
        let got = repo.switch_to(&OTHER(), &bring).wait().unwrap();
        assert_eq!(got, Switched::Done);
        assert_eq!((head(dir).as_str(), stashes(dir)), ("other", 0));
        let t = read(dir, "t");
        assert!(t.starts_with("other\n") && t.ends_with("mine\n"), "{t}");
        assert_eq!(read(dir, "new"), "n\n");
        assert_eq!(
            git(dir, &["diff", "--cached", "--name-only"]).trim(),
            "staged"
        );
    }

    #[test]
    fn left_changes_stay_in_a_stash() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let repo = two_branches(dir);
        write(dir, "u", "an untracked file in the way\n");
        let got = repo.switch_to(&OTHER(), &Changes::AsGitDoes).wait();
        assert_eq!(got.unwrap(), Switched::Blocked);
        let leave = Changes::Leave("Left on main".into());
        let got = repo.switch_to(&OTHER(), &leave).wait().unwrap();
        assert_eq!((got, head(dir).as_str()), (Switched::Done, "other"));
        assert_eq!(read(dir, "u"), "theirs\n");
        assert!(git(dir, &["stash", "list"]).contains("Left on main"));
    }

    #[test]
    fn changes_that_clash_are_kept_in_the_stash() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let repo = two_branches(dir);
        write(dir, "t", &read(dir, "t").replace("one", "mine"));
        let bring = Changes::Bring("moving".into());
        let got = repo.switch_to(&OTHER(), &bring).wait().unwrap();
        assert_eq!((got, head(dir).as_str()), (Switched::Clashed, "other"));
        assert_eq!(stashes(dir), 1);
    }

    #[test]
    fn a_switch_that_fails_puts_the_changes_back_and_leaves_older_stashes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let repo = two_branches(dir);
        write(dir, "t", "older\n");
        git(dir, &["stash", "push", "-q", "-m", "older"]);
        let bring = Changes::Bring("moving".into());
        let nowhere = To::Branch("nowhere".into());
        // With nothing to stash the older stash is not taken for ours.
        assert!(repo.switch_to(&nowhere, &bring).wait().is_err());
        assert_eq!(stashes(dir), 1);
        assert_eq!(git(dir, &["status", "--porcelain"]), "");

        write(dir, "t", "mine\n");
        assert!(repo.switch_to(&nowhere, &bring).wait().is_err());
        assert_eq!((head(dir).as_str(), stashes(dir)), ("main", 1));
        assert_eq!(read(dir, "t"), "mine\n");
    }

    #[test]
    fn a_catch_up_blocked_half_way_goes_back() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let repo = two_branches(dir);
        git(dir, &["update-ref", "refs/remotes/origin/late", "other"]);
        git(dir, &["branch", "late", "main"]);
        write(dir, "t", &read(dir, "t").replace("end", "mine"));
        let to = To::CatchUp {
            remote: "origin/late".into(),
            local: "late".into(),
        };
        let got = repo.switch_to(&to, &Changes::AsGitDoes).wait().unwrap();
        assert_eq!((got, head(dir).as_str()), (Switched::Blocked, "main"));
        let bring = Changes::Bring("moving".into());
        let got = repo.switch_to(&to, &bring).wait().unwrap();
        assert_eq!((got, head(dir).as_str()), (Switched::Done, "late"));
        assert_eq!(
            git(dir, &["rev-parse", "late"]),
            git(dir, &["rev-parse", "other"])
        );
        assert!(read(dir, "t").ends_with("mine\n"));
    }
}
