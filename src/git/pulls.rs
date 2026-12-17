//! The git side of pull requests: the commits a new pull request would contain, publishing its
//! branch, and reading a pull request's changes from commits fetched with `git fetch`.

use super::repo::Repo;
use super::runner::Progress;
use super::{GitError, Mode, diff};

/// One commit as a pull request's title and body are made from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub subject: String,
    pub body: String,
}

/// `git log` arguments for the commits on `head` not on `base`, oldest first.
pub fn between_args(base: &str, head: &str) -> Vec<String> {
    vec![
        "log".into(),
        "--reverse".into(),
        "--no-merges".into(),
        "--format=%s%x00%b%x1e".into(),
        format!("{base}..{head}"),
        "--".into(),
    ]
}

/// Reads [`between_args`] output: records end with `0x1e`, subject and body split by NUL.
pub fn parse_messages(bytes: &[u8]) -> Vec<Message> {
    String::from_utf8_lossy(bytes)
        .split('\x1e')
        .filter_map(|rec| {
            let rec = rec.trim_start_matches(['\n', '\r']);
            let (subject, body) = rec.split_once('\0')?;
            Some(Message {
                subject: subject.trim().to_string(),
                body: body.trim().to_string(),
            })
        })
        .collect()
}

/// `git push -u <remote> refs/heads/<branch>:refs/heads/<branch>`.
pub fn publish_args(remote: &str, branch: &str) -> Vec<String> {
    vec![
        "push".into(),
        "--progress".into(),
        "-u".into(),
        remote.into(),
        format!("refs/heads/{branch}:refs/heads/{branch}"),
    ]
}

impl Repo {
    /// The commits a pull request from `head` into `base` would contain, oldest first.
    pub async fn messages_between(&self, base: &str, head: &str) -> Result<Vec<Message>, GitError> {
        Ok(parse_messages(
            &self
                .git
                .run_async(between_args(base, head), Mode::Background)
                .await?,
        ))
    }

    /// Pushes `branch` to `remote` and makes it the upstream (a user action, streamed).
    pub async fn publish_branch(
        &self,
        remote: &str,
        branch: &str,
        progress: &Progress,
    ) -> Result<(), GitError> {
        self.git
            .run_streaming_async(publish_args(remote, branch), Mode::User, progress)
            .await
            .map(|_| ())
    }

    /// Whether the commit is in the local object store.
    pub async fn has_commit(&self, oid: &str) -> bool {
        !oid.is_empty()
            && self
                .git
                .run_async(
                    ["cat-file", "-e", &format!("{oid}^{{commit}}")],
                    Mode::Background,
                )
                .await
                .is_ok()
    }

    /// The files `head` changes since it left `base` (`base...head`).
    pub async fn range_files(
        &self,
        base: &str,
        head: &str,
    ) -> Result<Vec<diff::ChangedFile>, GitError> {
        diff::parse_name_status(
            &self
                .git
                .run_async(
                    [
                        "-c".to_string(),
                        "core.quotepath=false".into(),
                        "diff".into(),
                        "-z".into(),
                        "-M".into(),
                        "--name-status".into(),
                        format!("{base}...{head}"),
                        "--".into(),
                    ],
                    Mode::Background,
                )
                .await?,
        )
    }

    /// Fetches a pull request's head commits (`refs/pull/<n>/head`, forks included) without
    /// making a branch: only `FETCH_HEAD` changes.
    pub async fn fetch_pr_head(
        &self,
        remote: &str,
        number: u64,
        progress: &Progress,
    ) -> Result<(), GitError> {
        self.git
            .run_streaming_async(
                crate::forge::github::args::git_fetch_pr_head(remote, number),
                Mode::User,
                progress,
            )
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
    fn messages_parse_and_args() {
        let out = b"First\0Body line\n\x1e\nSecond\0\x1e\n";
        assert_eq!(
            parse_messages(out),
            [
                Message {
                    subject: "First".into(),
                    body: "Body line".into()
                },
                Message {
                    subject: "Second".into(),
                    body: String::new()
                }
            ]
        );
        assert!(parse_messages(b"").is_empty());
        assert_eq!(between_args("origin/main", "feat")[4], "origin/main..feat");
        assert_eq!(
            publish_args("origin", "feat/x"),
            [
                "push",
                "--progress",
                "-u",
                "origin",
                "refs/heads/feat/x:refs/heads/feat/x"
            ]
        );
    }

    #[test]
    fn branch_commits_range_files_and_publish_to_a_bare_remote() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("work");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        std::fs::write(dir.join("a.txt"), "a\n").unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-q", "-m", "base"]);
        git(&dir, &["switch", "-q", "-c", "feat"]);
        std::fs::write(dir.join("b c.txt"), "b\n").unwrap();
        git(&dir, &["add", "."]);
        git(&dir, &["commit", "-q", "-m", "Add b", "-m", "Why b."]);
        std::fs::write(dir.join("a.txt"), "a2\n").unwrap();
        git(&dir, &["commit", "-q", "-am", "Change a"]);
        let repo = user_repo(&dir);
        let msgs = repo.messages_between("main", "feat").wait().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].subject, "Add b");
        assert_eq!(msgs[0].body, "Why b.");
        let head = git(&dir, &["rev-parse", "feat"]).trim().to_string();
        assert!(repo.has_commit(&head).wait());
        assert!(!repo.has_commit(&"0".repeat(40)).wait());
        assert!(!repo.has_commit("").wait());
        let files = repo.range_files("main", &head).wait().unwrap();
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["a.txt", "b c.txt"]);
        let patch = repo
            .patch(&diff::PatchSource::Range {
                base: "main".into(),
                head: head.clone(),
                file: files[1].clone(),
            })
            .wait()
            .unwrap();
        assert!(patch.contains("+b"));

        let bare = tmp.path().join("remote.git");
        git(tmp.path(), &["init", "-q", "--bare", "remote.git"]);
        git(&dir, &["remote", "add", "origin", bare.to_str().unwrap()]);
        repo.publish_branch("origin", "feat", &Progress::default())
            .wait()
            .unwrap();
        assert_eq!(
            git(&dir, &["rev-parse", "--abbrev-ref", "feat@{upstream}"]).trim(),
            "origin/feat"
        );
    }
}
