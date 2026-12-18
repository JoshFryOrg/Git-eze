//! Stashes: the list (`git stash list` with a separator format), save, apply, pop and drop. A
//! stash is a commit whose first parent is the commit it was made on; its other parents (the
//! staged state, and the untracked files) are git's bookkeeping and are hidden from the graph.

use super::repo::Repo;
use super::{GitError, Mode};

/// Format read by [`parse`]: `%H %P %gd %at %gs`, unit-separated, one stash per line.
pub const FORMAT: &str = "--format=%H%x1f%P%x1f%gd%x1f%at%x1f%gs";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stash {
    pub id: String,
    /// The commit it was made on (the stash commit's first parent).
    pub base: String,
    /// git's bookkeeping commits: the staged state, and the untracked files when included.
    pub internal: Vec<String>,
    /// `stash@{0}`.
    pub selector: String,
    pub time: i64,
    /// `On main: message` or `WIP on main: <sha> <subject>`.
    pub message: String,
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Stash>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let f: Vec<&str> = line.split('\u{1f}').collect();
        let bad = || GitError::Parse {
            what: "stash list",
            detail: line.chars().take(200).collect(),
        };
        if f.len() != 5 {
            return Err(bad());
        }
        let mut parents = f[1].split(' ').filter(|p| !p.is_empty()).map(String::from);
        let base = parents.next().ok_or_else(bad)?;
        out.push(Stash {
            id: f[0].to_string(),
            base,
            internal: parents.collect(),
            selector: f[2].to_string(),
            time: f[3].parse().map_err(|_| bad())?,
            message: f[4].to_string(),
        });
    }
    Ok(out)
}

impl Repo {
    pub async fn stashes(&self) -> Result<Vec<Stash>, GitError> {
        parse(
            &self
                .git
                .run_async(["stash", "list", FORMAT], Mode::Background)
                .await?,
        )
    }

    /// Stashes the uncommitted changes (and untracked files when asked), with an optional message.
    pub async fn stash_push(&self, message: &str, untracked: bool) -> Result<(), GitError> {
        let mut args = vec!["stash", "push", "-q"];
        if untracked {
            args.push("--include-untracked");
        }
        if !message.is_empty() {
            args.extend(["-m", message]);
        }
        self.git.run_async(args, Mode::User).await.map(|_| ())
    }

    /// Stashes one file's changes only, untracked included, leaving every other change in place.
    pub async fn stash_path(&self, path: &str) -> Result<(), GitError> {
        self.git
            .run_async(
                [
                    "stash",
                    "push",
                    "-q",
                    "--include-untracked",
                    "-m",
                    path,
                    "--",
                    path,
                ],
                Mode::User,
            )
            .await
            .map(|_| ())
    }

    /// Re-applies a stash and keeps it. Conflicts leave markers in the files.
    pub async fn stash_apply(&self, selector: &str) -> Result<(), GitError> {
        self.git
            .run_async(["stash", "apply", "-q", selector], Mode::User)
            .await
            .map(|_| ())
    }

    /// Re-applies a stash and removes it; on a conflict git keeps the stash.
    pub async fn stash_pop(&self, selector: &str) -> Result<(), GitError> {
        self.git
            .run_async(["stash", "pop", "-q", selector], Mode::User)
            .await
            .map(|_| ())
    }

    pub async fn stash_drop(&self, selector: &str) -> Result<(), GitError> {
        self.backup("drop-stash", selector, "stash").await?;
        self.git
            .run_async(["stash", "drop", "-q", selector], Mode::User)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn parses_a_captured_list() {
        // From `git stash list` with FORMAT (git 2.56); the second was made with -u.
        let out = b"cc2a\x1f08d7 1000\x1fstash@{0}\x1f1797267268\x1fWIP on main: 08d7 again\nba97\x1f08d7 1000 1fbe\x1fstash@{1}\x1f1797267268\x1fOn main: my msg\n";
        let s = parse(out).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].base, "08d7");
        assert_eq!(s[1].internal, ["1000", "1fbe"]);
        assert_eq!(s[1].selector, "stash@{1}");
        assert_eq!(s[1].message, "On main: my msg");
        assert!(parse(b"a\x1fb\n").is_err());
    }

    #[test]
    fn stashing_one_file_leaves_the_others() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        std::fs::write(dir.join("a"), "1\n").unwrap();
        std::fs::write(dir.join("b"), "1\n").unwrap();
        git(&dir, &["add", "a", "b"]);
        git(&dir, &["commit", "-q", "-m", "one"]);
        std::fs::write(dir.join("a"), "2\n").unwrap();
        std::fs::write(dir.join("b"), "2\n").unwrap();
        repo.stash_path("a").wait().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a")).unwrap(), "1\n");
        assert_eq!(std::fs::read_to_string(dir.join("b")).unwrap(), "2\n");
        assert_eq!(repo.stashes().wait().unwrap()[0].message, "On main: a");
    }

    #[test]
    fn stashes_with_untracked_applies_pops_and_reports_a_pop_conflict() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let repo = user_repo(&dir);
        std::fs::write(dir.join("f"), "1\n").unwrap();
        git(&dir, &["add", "f"]);
        git(&dir, &["commit", "-q", "-m", "one"]);

        std::fs::write(dir.join("f"), "2\n").unwrap();
        std::fs::write(dir.join("new"), "n\n").unwrap();
        repo.stash_push("with new file", true).wait().unwrap();
        assert!(!dir.join("new").exists());
        let list = repo.stashes().wait().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].message, "On main: with new file");
        assert_eq!(
            list[0].internal.len(),
            2,
            "staged state and untracked files"
        );

        // The graph shows the stash as one node on its base, hiding git's bookkeeping commits.
        let (page, listed) = repo
            .graph_page(&Default::default(), 0, 100, &list)
            .wait()
            .unwrap();
        assert_eq!(
            listed, 4,
            "stash, its index and untracked commits, and the base"
        );
        assert_eq!(page.len(), 2);
        assert_eq!(page[0].id, list[0].id);
        assert_eq!(page[0].parents, [list[0].base.clone()]);

        repo.stash_apply("stash@{0}").wait().unwrap();
        assert!(dir.join("new").exists());
        assert_eq!(
            repo.stashes().wait().unwrap().len(),
            1,
            "apply keeps the stash"
        );
        git(&dir, &["checkout", "--", "f"]);
        std::fs::remove_file(dir.join("new")).unwrap();
        repo.stash_pop("stash@{0}").wait().unwrap();
        assert!(repo.stashes().wait().unwrap().is_empty());

        // Pop onto a conflicting commit: the stash stays and the conflict is reported.
        repo.stash_push("", false).wait().unwrap();
        std::fs::write(dir.join("f"), "3\n").unwrap();
        git(&dir, &["commit", "-q", "-am", "three"]);
        let err = repo.stash_pop("stash@{0}").wait().unwrap_err();
        assert!(matches!(err, GitError::Failed { .. }));
        // git reports the conflict on stdout; the app reads it from the status instead.
        assert!(
            repo.status()
                .wait()
                .unwrap()
                .files
                .iter()
                .any(|f| matches!(f.state, crate::git::status::FileState::Conflicted { .. }))
        );
        assert_eq!(
            repo.stashes().wait().unwrap().len(),
            1,
            "a failed pop keeps it"
        );
        git(&dir, &["checkout", "-f", "HEAD", "--", "f"]);
        git(&dir, &["reset", "-q"]);
        repo.stash_drop("stash@{0}").wait().unwrap();
        assert!(repo.stashes().wait().unwrap().is_empty());
    }
}
