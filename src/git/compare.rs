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

/// The changes a run of commits makes together: from the oldest's parent (or nothing, for a root
/// commit) to the newest. Picked commits with gaps between them count as the whole run
/// (decisions in plans/multi-commit-diff.md, D1 and D2).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Across {
    /// The revision the changes start from: the oldest commit's first parent, or the empty tree.
    pub from: String,
    /// The newest commit.
    pub to: String,
    pub files: Vec<ChangedFile>,
}

impl Repo {
    /// Two revisions as a run, oldest first: the one that is an ancestor of the other comes first;
    /// unrelated ones keep the order given. Both come back as full ids.
    pub async fn run_of(&self, a: &str, b: &str) -> Result<(String, String), GitError> {
        let a = self.resolve_commit(a).await?;
        let b = self.resolve_commit(b).await?;
        if a != b && self.is_ancestor(&b, &a).await? {
            Ok((b, a))
        } else {
            Ok((a, b))
        }
    }

    /// The files a run of commits changes, `oldest` to `newest` inclusive.
    pub async fn files_across(&self, oldest: &str, newest: &str) -> Result<Across, GitError> {
        let parent = self
            .git
            .run_async(
                [
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    "--end-of-options",
                    &format!("{oldest}^1"),
                ],
                Mode::Background,
            )
            .await;
        let from = match parent {
            Ok(out) => String::from_utf8_lossy(&out).trim().to_string(),
            // A root commit: its changes are everything it adds to the empty tree, whose id git
            // makes in the repository's own format.
            Err(GitError::Failed { .. }) => {
                let out = self
                    .git
                    .run_with_input_async(
                        ["hash-object", "-t", "tree", "--stdin"],
                        Mode::Background,
                        Some(b""),
                    )
                    .await?;
                String::from_utf8_lossy(&out).trim().to_string()
            }
            Err(e) => return Err(e),
        };
        let files = diff::parse_name_status(
            &self
                .git
                .run_async(files_args(&from, newest), Mode::Background)
                .await?,
        )?;
        Ok(Across {
            from,
            to: newest.to_string(),
            files,
        })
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

    fn paths(a: &Across) -> Vec<(char, String)> {
        a.files.iter().map(|f| (f.status, f.path.clone())).collect()
    }

    #[test]
    fn files_across_a_run_include_the_oldest_and_newest() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        let commit = |name: &str| {
            std::fs::write(dir.join(name), name).unwrap();
            git(dir, &["add", "."]);
            git(dir, &["commit", "-q", "-m", name]);
            git(dir, &["rev-parse", "HEAD"]).trim().to_string()
        };
        let root = commit("a.txt");
        let b = commit("b.txt");
        let c = commit("c.txt");
        let d = commit("d.txt");

        // Two commits with one between them: all three changes (D1, D2).
        let run = repo.files_across(&b, &d).wait().unwrap();
        assert_eq!(run.to, d);
        assert_eq!(run.from, root);
        assert_eq!(
            paths(&run),
            [('A', "b.txt"), ('A', "c.txt"), ('A', "d.txt")].map(|(s, p)| (s, p.to_string()))
        );

        // One commit on its own is its own change.
        let one = repo.files_across(&c, &c).wait().unwrap();
        assert_eq!(repo.run_of(&d, &b).wait().unwrap(), (b.clone(), d.clone()));
        assert_eq!(repo.run_of(&b, &d).wait().unwrap(), (b.clone(), d.clone()));
        assert_eq!(paths(&one), vec![('A', "c.txt".to_string())]);

        // A run from the root starts at the empty tree.
        let all = repo.files_across(&root, &b).wait().unwrap();
        assert_eq!(
            paths(&all),
            [('A', "a.txt"), ('A', "b.txt")].map(|(s, p)| (s, p.to_string()))
        );
        let p = repo
            .patch(&diff::PatchSource::Between {
                from: all.from.clone(),
                to: all.to.clone(),
                file: all.files[0].clone(),
            })
            .wait()
            .unwrap();
        assert!(p.contains("+a.txt"), "{p}");
    }

    #[test]
    fn files_across_a_merge_in_the_run() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        std::fs::write(dir.join("base.txt"), "b").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "base"]);
        let base = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        git(dir, &["switch", "-q", "-c", "side"]);
        std::fs::write(dir.join("side.txt"), "s").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "side"]);
        git(dir, &["switch", "-q", "main"]);
        std::fs::write(dir.join("main.txt"), "m").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "main"]);
        let first = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        git(dir, &["merge", "-q", "--no-edit", "side"]);
        let merge = git(dir, &["rev-parse", "HEAD"]).trim().to_string();

        let run = repo.files_across(&first, &merge).wait().unwrap();
        assert_eq!(run.from, base);
        assert_eq!(
            paths(&run),
            [('A', "main.txt"), ('A', "side.txt")].map(|(s, p)| (s, p.to_string()))
        );
    }
}
