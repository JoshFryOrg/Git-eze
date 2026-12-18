//! File history: the commits that touched one file, following renames, each with the file's
//! name in that commit (`git log --follow --name-status -z`).

use super::diff::{self, ChangedFile};
use super::log::Commit;
use super::repo::Repo;
use super::{GitError, Mode};

const FS: char = '\u{1f}';
const RS: char = '\u{1e}';

/// Each record starts with a record separator so the name-status entries after it belong to it.
const FORMAT: &str = "--format=%x1e%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s";

/// At most this many commits are listed.
pub const LIMIT: usize = 5_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileCommit {
    pub commit: Commit,
    /// The file as this commit changed it: its name then, and its old name for a rename.
    pub file: ChangedFile,
}

pub fn args(path: &str) -> Vec<String> {
    [
        "-c",
        "core.quotepath=false",
        "log",
        "--follow",
        "-M",
        "-z",
        "--name-status",
        FORMAT,
        &format!("--max-count={LIMIT}"),
        "HEAD",
        "--",
        path,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn bad(detail: &str) -> GitError {
    GitError::Parse {
        what: "file history",
        detail: detail.chars().take(200).collect(),
    }
}

/// Parses the output of [`args`]. `path` is today's name: a commit with no entry for the file (a
/// merge) gets the name the newer commits lead back to.
pub fn parse(bytes: &[u8], path: &str) -> Result<Vec<FileCommit>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    let mut current = path.to_string();
    for rec in text.split(RS).filter(|r| !r.trim().is_empty()) {
        let (header, rest) = rec.split_once('\0').unwrap_or((rec, ""));
        let f: Vec<&str> = header.split(FS).collect();
        if f.len() != 6 || !super::oid::is_full_id(f[0]) {
            return Err(bad(header));
        }
        let commit = Commit {
            id: f[0].to_string(),
            parents: f[1]
                .split(' ')
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect(),
            author_name: f[2].to_string(),
            author_email: f[3].to_string(),
            author_time: f[4].parse().map_err(|_| bad(header))?,
            subject: f[5].to_string(),
        };
        let entries = diff::parse_name_status(rest.trim_start_matches(['\n', '\r']).as_bytes())?;
        let file = entries
            .into_iter()
            .find(|e| e.path == current || e.old_path.is_none())
            .unwrap_or(ChangedFile {
                status: 'M',
                path: current.clone(),
                old_path: None,
            });
        if let Some(old) = &file.old_path {
            current = old.clone();
        } else {
            current = file.path.clone();
        }
        out.push(FileCommit { commit, file });
    }
    Ok(out)
}

impl Repo {
    /// The commits on HEAD that touched `path`, newest first, following renames.
    pub async fn file_history(&self, path: &str) -> Result<Vec<FileCommit>, GitError> {
        parse(
            &self.git.run_async(args(path), Mode::Background).await?,
            path,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::diff::PatchSource;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn parses_records_with_renames_and_merges() {
        let (a, b, c) = ("a".repeat(40), "b".repeat(40), "c".repeat(40));
        let text = format!(
            "\u{1e}{a}\u{1f}{b} {c}\u{1f}Ann\u{1f}ann@x\u{1f}3\u{1f}merge\0\
             \u{1e}{b}\u{1f}{c}\u{1f}Ann\u{1f}ann@x\u{1f}2\u{1f}rename\0\nR100\0old.txt\0new.txt\0\
             \u{1e}{c}\u{1f}\u{1f}Bo\u{1f}bo@x\u{1f}1\u{1f}add\0\nA\0old.txt\0"
        );
        let h = parse(text.as_bytes(), "new.txt").unwrap();
        assert_eq!(h.len(), 3);
        assert_eq!(h[0].file.path, "new.txt", "a merge keeps today's name");
        assert_eq!(h[1].file.old_path.as_deref(), Some("old.txt"));
        assert_eq!(h[2].file.path, "old.txt");
        assert_eq!(h[2].file.status, 'A');
        assert!(parse(b"\x1ebroken\0", "x").is_err());
    }

    #[test]
    fn follows_a_rename_in_a_temp_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        std::fs::write(dir.join("old name.txt"), "line one\nline two\nline three\n").unwrap();
        std::fs::write(dir.join("other.txt"), "x\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "add"]);
        git(dir, &["mv", "old name.txt", "new name.txt"]);
        git(dir, &["commit", "-q", "-m", "rename"]);
        std::fs::write(dir.join("other.txt"), "y\n").unwrap();
        git(dir, &["commit", "-q", "-am", "unrelated"]);
        std::fs::write(dir.join("new name.txt"), "line one\nline 2\nline three\n").unwrap();
        git(dir, &["commit", "-q", "-am", "edit"]);

        let h = repo.file_history("new name.txt").wait().unwrap();
        let subjects: Vec<&str> = h.iter().map(|f| f.commit.subject.as_str()).collect();
        assert_eq!(subjects, ["edit", "rename", "add"]);
        assert_eq!(h[2].file.path, "old name.txt");
        let patch = repo
            .patch(&PatchSource::Commit {
                id: h[0].commit.id.clone(),
                file: h[0].file.clone(),
            })
            .wait()
            .unwrap();
        assert!(patch.contains("+line 2"), "{patch}");
        let patch = repo
            .patch(&PatchSource::Commit {
                id: h[2].commit.id.clone(),
                file: h[2].file.clone(),
            })
            .wait()
            .unwrap();
        assert!(patch.contains("+line one"), "{patch}");
    }
}
