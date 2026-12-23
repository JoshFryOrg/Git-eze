//! Reading both sides of a change for a preview: the stored copies through `git cat-file
//! --batch` (`Repo::read_blob`) and the work-tree file through `app::file_edit::read_head`,
//! each capped. Runs off the UI thread; the summaries it calls are pure.

use super::{Side, summarize};
use crate::git::blob::{Blob, HEAD_BYTES, PREVIEW_CAP};
use crate::git::diff::PatchSource;
use crate::git::repo::Repo;

/// Where one side of a change comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// A revision's copy; empty for the staging area.
    Rev(String),
    /// The file in the work tree.
    WorkTree,
}

/// One side's source and the path it has there.
pub type At = (Source, String);

/// The old and new sides of a change, each with the path it has there (a rename has two), or
/// `None` for a side that does not exist (added, deleted). Pure.
pub fn sides(source: &PatchSource) -> (Option<At>, Option<At>) {
    use Source::*;
    let path = source.path().to_string();
    match source {
        PatchSource::Commit { id, file } => {
            let old = file.old_path.clone().unwrap_or_else(|| file.path.clone());
            (
                (file.status != 'A').then(|| (Rev(format!("{id}^")), old)),
                (file.status != 'D').then(|| (Rev(id.clone()), path)),
            )
        }
        PatchSource::Unstaged { .. } => (
            Some((Rev(String::new()), path.clone())),
            Some((WorkTree, path)),
        ),
        PatchSource::Staged { .. } => (
            Some((Rev("HEAD".into()), path.clone())),
            Some((Rev(String::new()), path)),
        ),
        PatchSource::Untracked { .. } => (None, Some((WorkTree, path))),
        PatchSource::Compare { id, file } => {
            let old = file.old_path.clone().unwrap_or_else(|| file.path.clone());
            (Some((Rev(id.clone()), old)), Some((WorkTree, path)))
        }
        PatchSource::Range { base, head, file }
        | PatchSource::Between {
            from: base,
            to: head,
            file,
        } => {
            let old = file.old_path.clone().unwrap_or_else(|| file.path.clone());
            (
                (file.status != 'A').then(|| (Rev(base.clone()), old)),
                (file.status != 'D').then(|| (Rev(head.clone()), path)),
            )
        }
        PatchSource::Blob { rev, .. } => (None, Some((Rev(rev.clone()), path))),
    }
}

/// Why a side could not be read. The UI words for a refusal are in `ui::strings`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReadError {
    /// git's own error.
    Git(String),
    /// The work-tree file was refused or could not be read.
    File(crate::app::file_edit::Refusal),
}

/// Reads one side: the whole file up to `cap`, or only its first [`HEAD_BYTES`] past it.
/// `Ok(None)` when the file is not there.
pub async fn read(
    repo: &Repo,
    source: &Source,
    path: &str,
    cap: u64,
) -> Result<Option<Blob>, ReadError> {
    let mut blob = match source {
        Source::Rev(rev) => repo
            .read_blob(rev, path, cap)
            .await
            .map_err(|e| ReadError::Git(e.to_string()))?,
        Source::WorkTree => match crate::app::file_edit::read_head(&repo.root, path, cap) {
            Ok(b) => Some(b),
            Err(crate::app::file_edit::Refusal::Missing) => None,
            Err(e) => return Err(ReadError::File(e)),
        },
    };
    // Past the cap only the start is kept: enough for every header-only summary.
    if let Some(b) = blob.as_mut()
        && !b.complete
    {
        b.bytes
            .truncate(usize::try_from(HEAD_BYTES).unwrap_or(usize::MAX));
    }
    Ok(blob)
}

/// One side, read and summarised.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub side: Side,
    /// The bytes read (whole, or the start past the cap), for drawing.
    pub blob: Blob,
}

/// Both sides of a change, read and summarised: `None` for a side that does not exist.
#[derive(Clone, Debug, Default)]
pub struct Pair {
    pub old: Option<Result<Loaded, ReadError>>,
    pub new: Option<Result<Loaded, ReadError>>,
}

/// The cap for a read: [`PREVIEW_CAP`], or no cap once the user chose "Preview anyway".
pub fn cap(anyway: bool) -> u64 {
    if anyway { u64::MAX / 2 } else { PREVIEW_CAP }
}

/// Reads and summarises both sides of `source`.
pub async fn load_pair(repo: &Repo, source: &PatchSource, anyway: bool) -> Pair {
    let (old, new) = sides(source);
    load_pair_at(repo, old, new, anyway).await
}

/// Reads and summarises two sides given by where they are (a binary conflict's stages).
pub async fn load_pair_at(repo: &Repo, old: Option<At>, new: Option<At>, anyway: bool) -> Pair {
    let one = async |side: Option<At>| -> Option<Result<Loaded, ReadError>> {
        let (src, path) = side?;
        match read(repo, &src, &path, cap(anyway)).await {
            Ok(Some(blob)) => Some(Ok(Loaded {
                side: summarize(&path, &blob),
                blob,
            })),
            Ok(None) => None,
            Err(e) => Some(Err(e)),
        }
    };
    // Both at once: each is a git process of its own.
    let (old, new) = smol::future::zip(one(old), one(new)).await;
    Pair { old, new }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::diff::ChangedFile;
    use crate::git::repo::testutil;

    fn file(status: char) -> ChangedFile {
        ChangedFile {
            status,
            path: "a.png".into(),
            old_path: None,
        }
    }

    #[test]
    fn sides_follow_the_source() {
        use Source::*;
        let p = || "a.png".to_string();
        let c = PatchSource::Commit {
            id: "abc".into(),
            file: file('M'),
        };
        assert_eq!(
            sides(&c),
            (
                Some((Rev("abc^".into()), p())),
                Some((Rev("abc".into()), p()))
            )
        );
        let added = PatchSource::Commit {
            id: "abc".into(),
            file: file('A'),
        };
        assert_eq!(sides(&added).0, None);
        let renamed = PatchSource::Commit {
            id: "abc".into(),
            file: ChangedFile {
                status: 'R',
                path: "b.png".into(),
                old_path: Some("a.png".into()),
            },
        };
        assert_eq!(sides(&renamed).0.unwrap().1, "a.png");
        assert_eq!(
            sides(&PatchSource::Unstaged { path: p() }),
            (Some((Rev(String::new()), p())), Some((WorkTree, p())))
        );
        assert_eq!(
            sides(&PatchSource::Staged { path: p() }),
            (
                Some((Rev("HEAD".into()), p())),
                Some((Rev(String::new()), p()))
            )
        );
        assert_eq!(
            sides(&PatchSource::Untracked { path: p() }),
            (None, Some((WorkTree, p())))
        );
    }

    #[test]
    fn reads_a_revision_the_index_and_the_work_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("r");
        std::fs::create_dir_all(&root).unwrap();
        testutil::init(&root);
        let repo = testutil::user_repo(&root);
        std::fs::write(root.join("p.bin"), b"\0one").unwrap();
        testutil::git(&root, &["add", "p.bin"]);
        testutil::git(&root, &["commit", "-qm", "bin"]);
        std::fs::write(root.join("p.bin"), b"\0two!").unwrap();
        let pair = load_pair(
            &repo,
            &PatchSource::Unstaged {
                path: "p.bin".into(),
            },
            false,
        )
        .wait();
        let old = pair.old.unwrap().unwrap();
        let new = pair.new.unwrap().unwrap();
        assert_eq!(
            (old.side.size, old.blob.bytes.as_slice()),
            (4, &b"\0one"[..])
        );
        assert_eq!(
            (new.side.size, new.side.kind),
            (5, super::super::Kind::Binary)
        );
        let gone = read(&repo, &Source::Rev("HEAD".into()), "none.bin", 10)
            .wait()
            .unwrap();
        assert!(gone.is_none());
        assert!(
            read(&repo, &Source::WorkTree, "none.bin", 10)
                .wait()
                .unwrap()
                .is_none()
        );
    }
}
