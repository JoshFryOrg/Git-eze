//! "Open in system player" (plan P7b, the first option the video research recommends): a
//! stored copy of a video is written into the app's cache folder, named by a hash of its bytes,
//! and handed to the operating system's default program. The work-tree copy is opened where it
//! is. Copies older than a day are removed whenever a new one is written, so the folder does
//! not grow. Frames drawn inside the app (through an optional `ffmpeg`) are the follow-up.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::load::{ReadError, Source, read};
use crate::git::repo::Repo;

/// How long a written copy is kept.
pub const KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// The file name a copy gets: the hash of its bytes, with the original extension. Pure.
pub fn copy_name(path: &str, bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let hash: String = Sha256::digest(bytes)
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect();
    let ext: String = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(8)
        .collect();
    if ext.is_empty() {
        hash
    } else {
        format!("{hash}.{ext}")
    }
}

/// Removes copies in `dir` last changed before `now - KEEP`.
pub fn prune(dir: &Path, now: SystemTime) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > KEEP));
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// The file to hand to the system for one side: the work-tree file itself, or a copy of the
/// stored version written into `dir`. Reads the whole file (a user action, one at a time).
pub async fn file_for(
    repo: &Repo,
    source: &Source,
    path: &str,
    dir: &Path,
) -> Result<PathBuf, ReadError> {
    if *source == Source::WorkTree {
        return crate::app::file_edit::resolve(&repo.root, path).map_err(ReadError::File);
    }
    let blob = read(repo, source, path, u64::MAX / 2)
        .await?
        .ok_or(ReadError::File(crate::app::file_edit::Refusal::Missing))?;
    let io = |e: std::io::Error| ReadError::File(crate::app::file_edit::Refusal::Io(e.to_string()));
    std::fs::create_dir_all(dir).map_err(io)?;
    prune(dir, SystemTime::now());
    let file = dir.join(copy_name(path, &blob.bytes));
    if !file.is_file() {
        std::fs::write(&file, &blob.bytes).map_err(io)?;
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil;

    #[test]
    fn names_by_content_and_prunes_old_copies() {
        let a = copy_name("v/clip.MP4", b"one");
        assert!(a.ends_with(".mp4") && a.len() == 32 + 4);
        assert_eq!(a, copy_name("other.mp4", b"one"));
        assert_ne!(a, copy_name("clip.mp4", b"two"));
        assert!(!copy_name("noext", b"x").contains('.'));
        assert!(copy_name("x.m$4", b"x").ends_with(".m4"));
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("old"), b"x").unwrap();
        prune(
            tmp.path(),
            SystemTime::now() + KEEP + Duration::from_secs(5),
        );
        assert!(!tmp.path().join("old").exists());
    }

    #[test]
    fn writes_a_stored_copy_and_opens_the_work_tree_file_in_place() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("r");
        std::fs::create_dir_all(&root).unwrap();
        testutil::init(&root);
        let repo = testutil::user_repo(&root);
        std::fs::write(root.join("v.webm"), b"\x1a\x45\xdf\xa3old").unwrap();
        testutil::git(&root, &["add", "v.webm"]);
        testutil::git(&root, &["commit", "-qm", "v"]);
        std::fs::write(root.join("v.webm"), b"\x1a\x45\xdf\xa3new").unwrap();
        let cache = tmp.path().join("cache");
        let old = file_for(&repo, &Source::Rev("HEAD".into()), "v.webm", &cache)
            .wait()
            .unwrap();
        assert!(old.starts_with(&cache));
        assert_eq!(std::fs::read(&old).unwrap(), b"\x1a\x45\xdf\xa3old");
        let new = file_for(&repo, &Source::WorkTree, "v.webm", &cache)
            .wait()
            .unwrap();
        assert_eq!(std::fs::read(&new).unwrap(), b"\x1a\x45\xdf\xa3new");
        assert!(!new.starts_with(&cache));
    }
}
