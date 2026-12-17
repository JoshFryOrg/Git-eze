//! Comparing two revisions (commits or branches): the files that differ, the commits only on
//! each side, and taking a file from another revision.

use super::diff::{self, ChangedFile};
use super::log::{self, Commit};
use super::repo::Repo;
use super::{GitError, Mode};

/// At most this many commits are listed on each side.
pub const SIDE_LIMIT: usize = 1_000;

/// Two revisions side by side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Comparison {
    /// The files that differ from `a` to `b`.
    pub files: Vec<ChangedFile>,
    /// Commits reachable from `a` but not `b`, and the reverse (newest first, capped).
    pub only_a: Vec<Commit>,
    pub only_b: Vec<Commit>,
    /// The full counts on each side (`rev-list --left-right --count`).
    pub count_a: usize,
    pub count_b: usize,
}

pub fn files_args(a: &str, b: &str) -> Vec<String> {
    [
        "-c",
        "core.quotepath=false",
        "diff",
        "-z",
        "-M",
        "--name-status",
        a,
        b,
        "--",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Commits in `b` that `a` lacks (`a..b`).
pub fn only_args(a: &str, b: &str) -> Vec<String> {
    vec![
        "log".into(),
        "--topo-order".into(),
        log::FORMAT.into(),
        format!("--max-count={SIDE_LIMIT}"),
        format!("{a}..{b}"),
        "--".into(),
    ]
}

pub fn counts_args(a: &str, b: &str) -> Vec<String> {
    vec![
        "rev-list".into(),
        "--left-right".into(),
        "--count".into(),
        format!("{a}...{b}"),
        "--".into(),
    ]
}

/// Reads `rev-list --left-right --count` output: `<left>\t<right>`.
pub fn parse_counts(bytes: &[u8]) -> Result<(usize, usize), GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut f = text.split_whitespace().map(str::parse::<usize>);
    match (f.next(), f.next(), f.next()) {
        (Some(Ok(l)), Some(Ok(r)), None) => Ok((l, r)),
        _ => Err(GitError::Parse {
            what: "rev-list counts",
            detail: text.chars().take(80).collect(),
        }),
    }
}

impl Repo {
    /// The commit a revision names (a branch, tag or id), or an error saying it names none.
    pub async fn resolve_commit(&self, rev: &str) -> Result<String, GitError> {
        let out = self
            .git
            .run_async(
                [
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    "--end-of-options",
                    &format!("{rev}^{{commit}}"),
                ],
                Mode::Background,
            )
            .await?;
        Ok(String::from_utf8_lossy(&out).trim().to_string())
    }

    /// Compares `a` with `b`.
    pub async fn compare(&self, a: &str, b: &str) -> Result<Comparison, GitError> {
        let files = diff::parse_name_status(
            &self
                .git
                .run_async(files_args(a, b), Mode::Background)
                .await?,
        )?;
        let only_b = log::parse(
            &self
                .git
                .run_async(only_args(a, b), Mode::Background)
                .await?,
        )?;
        let only_a = log::parse(
            &self
                .git
                .run_async(only_args(b, a), Mode::Background)
                .await?,
        )?;
        let (count_a, count_b) = parse_counts(
            &self
                .git
                .run_async(counts_args(a, b), Mode::Background)
                .await?,
        )?;
        Ok(Comparison {
            files,
            only_a,
            only_b,
            count_a,
            count_b,
        })
    }

    /// The full message of a commit, as written.
    pub async fn commit_message(&self, id: &str) -> Result<String, GitError> {
        let out = self
            .git
            .run_async(
                ["show", "-s", "--format=%B", "--no-color", id, "--"],
                Mode::Background,
            )
            .await?;
        Ok(String::from_utf8_lossy(&out).trim_end().to_string())
    }

    /// Puts `path` as it is in `rev` into the working tree and the index (a user action).
    pub async fn checkout_file(&self, rev: &str, path: &str) -> Result<(), GitError> {
        self.git
            .run_async(["checkout", rev, "--", path], Mode::User)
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
    fn counts_parse() {
        assert_eq!(parse_counts(b"3\t5\n").unwrap(), (3, 5));
        assert!(parse_counts(b"x").is_err());
        assert!(parse_counts(b"1\t2\t3").is_err());
    }

    #[test]
    fn compares_two_branches_and_takes_a_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        std::fs::write(dir.join("a b.txt"), "base\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "base"]);
        git(dir, &["switch", "-q", "-c", "feature/one"]);
        std::fs::write(dir.join("a b.txt"), "feature\n").unwrap();
        std::fs::write(dir.join("new.txt"), "n\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "f1"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "f2"]);
        git(dir, &["switch", "-q", "main"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "m1"]);

        let c = repo.compare("main", "feature/one").wait().unwrap();
        assert_eq!(c.files.len(), 2);
        assert_eq!((c.count_a, c.count_b), (1, 2));
        assert_eq!(c.only_a[0].subject, "m1");
        let subjects: Vec<&str> = c.only_b.iter().map(|x| x.subject.as_str()).collect();
        assert_eq!(subjects, ["f2", "f1"]);
        let p = repo
            .patch(&diff::PatchSource::Between {
                from: "main".into(),
                to: "feature/one".into(),
                file: c
                    .files
                    .iter()
                    .find(|f| f.path == "a b.txt")
                    .unwrap()
                    .clone(),
            })
            .wait()
            .unwrap();
        assert!(p.contains("-base\n+feature"), "{p}");

        assert!(repo.resolve_commit("feature/one").wait().unwrap().len() >= 40);
        assert!(repo.resolve_commit("no-such-thing").wait().is_err());

        repo.checkout_file("feature/one", "a b.txt").wait().unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.join("a b.txt")).unwrap(),
            "feature\n"
        );
        assert!(
            repo.status()
                .wait()
                .unwrap()
                .files
                .iter()
                .any(|f| f.path == "a b.txt"),
            "now staged"
        );

        git(
            dir,
            &[
                "commit",
                "-q",
                "-m",
                "see https://x.test and #1\n\nbody line",
            ],
        );
        let id = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(
            repo.commit_message(&id).wait().unwrap(),
            "see https://x.test and #1\n\nbody line"
        );
    }
}
