//! Reading a file's stored copy (a blob) for a preview: `git cat-file --batch`, fed one object
//! name on stdin, answers with a header carrying the size and then the bytes. Only the first
//! `cap` bytes are read (`Runner::run_head`), so a 500 MB video costs a header read, not 500 MB
//! of memory; the size from the header says whether the copy is whole.

use super::repo::Repo;
use super::{GitError, Mode};

/// The largest file previewed without asking (maintainer's answer D4, 2026-12-16: 10 MB, with a
/// "Preview anyway" button past it).
pub const PREVIEW_CAP: u64 = 10 * 1024 * 1024;

/// How much of a file past the cap is still read, for summaries that need only its start
/// (video length, archive type, image size).
pub const HEAD_BYTES: u64 = 1024 * 1024;

/// A file's bytes as read for a preview.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blob {
    /// The whole file's size in bytes.
    pub size: u64,
    /// The bytes read: all of them, or only the first part when `complete` is false.
    pub bytes: Vec<u8>,
    /// Whether `bytes` is the whole file.
    pub complete: bool,
}

/// What `git cat-file --batch` said about one object. Pure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Batch {
    /// The object is not there (a path not in that revision).
    Missing,
    /// Found: its type (`blob`, `tree`, ...), its size, and the bytes that followed the header
    /// (at most `size`).
    Found {
        kind: String,
        size: u64,
        body: Vec<u8>,
    },
}

/// Parses `git cat-file --batch` output for one object, which may be cut short. Pure.
pub fn parse_batch(out: &[u8]) -> Result<Batch, String> {
    let nl = out
        .iter()
        .position(|&b| b == b'\n')
        .ok_or_else(|| "no header from git cat-file".to_string())?;
    let header = std::str::from_utf8(&out[..nl]).map_err(|e| e.to_string())?;
    let parts: Vec<&str> = header.split(' ').collect();
    match parts.as_slice() {
        [_, "missing"] | [_, "ambiguous"] => Ok(Batch::Missing),
        [_, kind, size] => {
            let size: u64 = size
                .parse()
                .map_err(|_| format!("bad size in {header:?}"))?;
            let rest = &out[nl + 1..];
            let take = rest.len().min(usize::try_from(size).unwrap_or(usize::MAX));
            Ok(Batch::Found {
                kind: (*kind).to_string(),
                size,
                body: rest[..take].to_vec(),
            })
        }
        _ if header.ends_with(" missing") => Ok(Batch::Missing),
        _ => Err(format!("unexpected header {header:?}")),
    }
}

/// The object name for `path` at `rev`: `rev:path`, or `:path` (the staging area) when `rev`
/// is empty. `None` for a path `--batch` cannot carry (a line break in it).
pub fn spec(rev: &str, path: &str) -> Option<String> {
    (!path.contains('\n') && !rev.contains('\n')).then(|| format!("{rev}:{path}"))
}

impl Repo {
    /// One side of a diff's whole file as text, for syntax colours: `None` when the side is
    /// absent, not text, or larger than `cap` bytes. A background read.
    pub async fn side_text(&self, side: &super::diff::Side, cap: u64) -> Option<String> {
        let bytes = match side {
            super::diff::Side::Nothing => return None,
            super::diff::Side::Rev { rev, path } => match self.read_blob(rev, path, cap).await {
                Ok(Some(b)) if b.complete => b.bytes,
                _ => return None,
            },
            // A file on disk is read by `worktree_text`, off the UI thread, by the caller.
            super::diff::Side::WorkTree(_) => return None,
        };
        String::from_utf8(bytes).ok()
    }
}

/// A working-tree file as text, for syntax colours: `None` when it is missing, not a file, not
/// text, or larger than `cap` bytes. Reads the disk: call it off the UI thread.
pub fn worktree_text(full: &std::path::Path, cap: u64) -> Option<String> {
    let meta = std::fs::metadata(full).ok()?;
    if !meta.is_file() || meta.len() > cap {
        return None;
    }
    String::from_utf8(std::fs::read(full).ok()?).ok()
}

impl Repo {
    /// The blob for `path` at `rev` (empty `rev`: the staging area), reading at most `cap`
    /// bytes of it. `Ok(None)` when the path is not there. A background read, logged.
    pub async fn read_blob(
        &self,
        rev: &str,
        path: &str,
        cap: u64,
    ) -> Result<Option<Blob>, GitError> {
        let Some(spec) = spec(rev, path) else {
            return Ok(None);
        };
        let input = format!("{spec}\n");
        // The header line is short: an object id, a type and a size.
        let max = usize::try_from(cap.saturating_add(256)).unwrap_or(usize::MAX);
        let (out, _) = self
            .git
            .run_head_async(
                ["cat-file", "--batch"],
                Mode::Background,
                input.as_bytes(),
                max,
            )
            .await?;
        match parse_batch(&out) {
            Ok(Batch::Missing) => Ok(None),
            Ok(Batch::Found { kind, .. }) if kind != "blob" => Ok(None),
            Ok(Batch::Found { size, mut body, .. }) => {
                // The header's slack may let a few bytes past the cap through.
                body.truncate(usize::try_from(cap).unwrap_or(usize::MAX));
                Ok(Some(Blob {
                    complete: body.len() as u64 == size,
                    size,
                    bytes: body,
                }))
            }
            Err(e) => Err(GitError::Failed {
                command: "git cat-file --batch".into(),
                code: None,
                stderr: e,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn parses_found_missing_and_cut_short_answers() {
        let out = b"0123abcd blob 5\nhello\n";
        assert_eq!(
            parse_batch(out).unwrap(),
            Batch::Found {
                kind: "blob".into(),
                size: 5,
                body: b"hello".to_vec()
            }
        );
        assert_eq!(parse_batch(b"HEAD:nope missing\n").unwrap(), Batch::Missing);
        assert_eq!(
            parse_batch(b"HEAD:a b c missing\n").unwrap(),
            Batch::Missing
        );
        // Cut short: the size says 100, three bytes arrived.
        let Batch::Found { size, body, .. } = parse_batch(b"ab blob 100\nabc").unwrap() else {
            panic!()
        };
        assert_eq!((size, body.len()), (100, 3));
        assert!(parse_batch(b"no newline").is_err());
        assert!(parse_batch(b"x blob notanumber\n").is_err());
        assert_eq!(spec("", "a.png").as_deref(), Some(":a.png"));
        assert_eq!(spec("HEAD", "a\nb"), None);
    }

    #[test]
    fn reads_a_blob_whole_or_only_its_start() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let data: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(tmp.path().join("b.bin"), &data).unwrap();
        git(tmp.path(), &["add", "b.bin"]);
        git(tmp.path(), &["commit", "-q", "-m", "one"]);
        let repo = user_repo(tmp.path());
        let whole = repo
            .read_blob("HEAD", "b.bin", PREVIEW_CAP)
            .wait()
            .unwrap()
            .unwrap();
        assert!(whole.complete);
        assert_eq!(whole.bytes, data);
        let head = repo
            .read_blob("HEAD", "b.bin", 100)
            .wait()
            .unwrap()
            .unwrap();
        assert!(!head.complete);
        assert_eq!(head.size, 5000);
        assert_eq!(head.bytes, data[..100]);
        let staged = repo
            .read_blob("", "b.bin", PREVIEW_CAP)
            .wait()
            .unwrap()
            .unwrap();
        assert_eq!(staged.bytes, data);
        assert_eq!(repo.read_blob("HEAD", "none.bin", 10).wait().unwrap(), None);
        assert!(
            repo.git
                .log
                .snapshot()
                .iter()
                .any(|e| e.display.contains("cat-file --batch") && e.background)
        );
    }
}
