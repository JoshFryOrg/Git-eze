//! Writes to what is not checked out: a branch caught up or pushed from its menu without
//! switching to it, one remote fetched, a tag taken off the server.

use super::repo::Repo;
use super::runner::Progress;
use super::{GitError, Mode};

impl Repo {
    /// Moves `branch`, which is not checked out, straight ahead to `full_ref` (`refs/heads/main`),
    /// or refuses: `git fetch . <full_ref>:refs/heads/<branch>` never forces, and git itself
    /// refuses a branch that is checked out in any worktree. Nothing in the working tree changes.
    pub async fn catch_up_branch(&self, branch: &str, full_ref: &str) -> Result<(), GitError> {
        let to = format!("refs/heads/{branch}");
        self.backup("fast-forward", &to, branch).await?;
        // The user's own fetch settings (prune, tags, submodules) are about servers, not this.
        self.git
            .run_async(
                [
                    "fetch",
                    "--no-write-fetch-head",
                    "--no-tags",
                    "--no-prune",
                    "--no-recurse-submodules",
                    ".",
                    &format!("{full_ref}:{to}"),
                ],
                Mode::User,
            )
            .await
            .map(|_| ())
    }

    /// Pushes `branch` without switching to it: to where git says it pushes, else to its own name
    /// on the default remote, which it then follows. A branch that follows one of another name
    /// (`fix` following `origin/main`) goes to its own name, never onto that one. Never forced.
    pub async fn push_other_branch(
        &self,
        branch: &str,
        progress: &Progress,
    ) -> Result<(), GitError> {
        let from = format!("refs/heads/{branch}");
        let out = self
            .git
            .run_async(
                [
                    "for-each-ref",
                    "--format=%(push:remotename)%00%(push)%00%(upstream)",
                    "--",
                    &from,
                ],
                Mode::Background,
            )
            .await?;
        let text = String::from_utf8_lossy(&out);
        let mut parts = text.trim_end_matches(['\r', '\n']).split('\0');
        let mut next = || parts.next().unwrap_or_default().to_string();
        let (remote, push, upstream) = (next(), next(), next());
        let remote = match remote.is_empty() {
            true => self.default_remote().await?,
            false => remote,
        };
        let there = push
            .strip_prefix(&format!("refs/remotes/{remote}/"))
            .unwrap_or(branch);
        let mut args = vec!["push".to_string(), "--progress".into()];
        if upstream.is_empty() {
            args.push("-u".into());
        }
        args.extend(["--".into(), remote, format!("{from}:refs/heads/{there}")]);
        self.git
            .run_streaming_async(args, Mode::User, progress)
            .await
            .map(|_| ())
    }

    /// Fetches one remote and forgets its deleted branches.
    pub async fn fetch_remote(&self, remote: &str, progress: &Progress) -> Result<(), GitError> {
        self.git
            .run_streaming_async(
                ["fetch", "--prune", "--progress", "--", remote],
                Mode::User,
                progress,
            )
            .await
            .map(|_| ())
    }

    /// Deletes tag `name` on `remote`; the tag here stays.
    pub async fn delete_remote_tag(
        &self,
        remote: &str,
        name: &str,
        progress: &Progress,
    ) -> Result<(), GitError> {
        let tag = format!("refs/tags/{name}");
        self.git
            .run_streaming_async(
                ["push", "--progress", "--delete", "--", remote, &tag],
                Mode::User,
                progress,
            )
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn repo_in(tmp: &Path) -> (PathBuf, Repo) {
        let dir = tmp.join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        (dir, repo)
    }

    /// Writes `text` to `file`, commits it and gives the commit's id.
    fn commit(dir: &Path, file: &str, text: &str, message: &str) -> String {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", file]);
        git(dir, &["commit", "-q", "-m", message]);
        at(dir, "HEAD")
    }

    fn with_server(tmp: &Path, dir: &Path) -> PathBuf {
        let server = tmp.join("server.git");
        git(dir, &["init", "-q", "--bare", server.to_str().unwrap()]);
        git(dir, &["remote", "add", "origin", server.to_str().unwrap()]);
        server
    }

    fn at(dir: &Path, rev: &str) -> String {
        git(dir, &["rev-parse", rev]).trim().to_string()
    }

    #[test]
    fn a_branch_not_checked_out_catches_up_or_is_left_alone() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, repo) = repo_in(tmp.path());
        // Settings about servers must not reach this.
        git(&dir, &["config", "fetch.prune", "true"]);
        let base = commit(&dir, "a", "1", "one");
        git(&dir, &["branch", "develop"]);
        git(&dir, &["branch", "bystander"]);
        let ahead = commit(&dir, "b", "2", "two");
        std::fs::write(dir.join("a"), "unsaved").unwrap();
        repo.catch_up_branch("develop", "refs/heads/main")
            .wait()
            .unwrap();
        assert_eq!(at(&dir, "develop"), ahead);
        assert_eq!(at(&dir, "bystander"), base, "no other branch moves");
        assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "main");
        assert_eq!(
            std::fs::read_to_string(dir.join("a")).unwrap(),
            "unsaved",
            "the files are not touched"
        );
        let backups = repo.backups().wait().unwrap();
        assert_eq!(
            (backups[0].what.as_str(), &backups[0].id),
            ("develop", &base)
        );

        // Parted: refused, and nothing moves.
        git(&dir, &["checkout", "-q", "-f", "bystander"]);
        let own = commit(&dir, "c", "3", "its own");
        git(&dir, &["checkout", "-q", "main"]);
        assert!(
            repo.catch_up_branch("bystander", "refs/heads/main")
                .wait()
                .is_err()
        );
        assert_eq!(at(&dir, "bystander"), own);

        // Checked out in another worktree: git refuses, or its files would no longer match it.
        git(&dir, &["branch", "held", &base]);
        let other = tmp.path().join("other");
        git(
            &dir,
            &["worktree", "add", "-q", other.to_str().unwrap(), "held"],
        );
        assert!(
            repo.catch_up_branch("held", "refs/heads/main")
                .wait()
                .is_err()
        );
        assert_eq!(at(&dir, "held"), base);
    }

    #[test]
    fn a_branch_not_checked_out_is_pushed_to_its_own_name() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, repo) = repo_in(tmp.path());
        let server = with_server(tmp.path(), &dir);
        let base = commit(&dir, "a", "1", "one");
        git(&dir, &["push", "-q", "-u", "origin", "main"]);
        // `fix` follows origin/main, as `git switch -c fix origin/main` leaves it.
        git(&dir, &["checkout", "-q", "-b", "fix", "origin/main"]);
        let mine = commit(&dir, "b", "2", "two");
        git(&dir, &["checkout", "-q", "main"]);
        let p = Progress::default();
        repo.push_other_branch("fix", &p).wait().unwrap();
        assert_eq!(at(&server, "refs/heads/fix"), mine);
        assert_eq!(at(&server, "refs/heads/main"), base, "never onto main");
        // One that follows nothing follows its copy from then on.
        git(&dir, &["branch", "new", "fix"]);
        repo.push_other_branch("new", &p).wait().unwrap();
        assert_eq!(at(&server, "refs/heads/new"), mine);
        assert_eq!(
            git(&dir, &["rev-parse", "--abbrev-ref", "new@{upstream}"]).trim(),
            "origin/new"
        );
        // With push.default = upstream the user chose the followed branch.
        git(&dir, &["config", "push.default", "upstream"]);
        repo.push_other_branch("fix", &p).wait().unwrap();
        assert_eq!(at(&server, "refs/heads/main"), mine);
        // The server has commits this branch lacks: refused, never forced.
        git(&dir, &["branch", "-f", "new", &base]);
        assert!(repo.push_other_branch("new", &p).wait().is_err());
        assert_eq!(at(&server, "refs/heads/new"), mine);
    }

    #[test]
    fn one_remote_is_fetched_and_a_tag_leaves_only_the_server() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, repo) = repo_in(tmp.path());
        let server = with_server(tmp.path(), &dir);
        commit(&dir, "a", "1", "one");
        git(&dir, &["tag", "v1"]);
        // A branch of the tag's name must not go in its place.
        git(&dir, &["branch", "v1"]);
        git(
            &dir,
            &[
                "push",
                "-q",
                "origin",
                "main",
                "refs/heads/v1",
                "refs/tags/v1",
            ],
        );
        // A second remote that cannot be reached does not matter to the first.
        git(&dir, &["remote", "add", "gone", "./nowhere.git"]);
        let p = Progress::default();
        git(&server, &["branch", "theirs", "main"]);
        repo.fetch_remote("origin", &p).wait().unwrap();
        assert!(git(&dir, &["branch", "-r"]).contains("origin/theirs"));
        repo.delete_remote_tag("origin", "v1", &p).wait().unwrap();
        assert_eq!(git(&server, &["tag"]), "");
        assert!(git(&server, &["branch"]).contains("v1"));
        assert_eq!(git(&dir, &["tag"]).trim(), "v1", "the one here stays");
    }
}
