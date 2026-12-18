//! Git LFS through the user's `git lfs`: whether the repo uses it and whether it is installed,
//! track / untrack, pointers and their real content, locks, files and storage. Every call goes
//! through `Runner` like any other git command.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::repo::Repo;
use super::{GitError, Mode};

/// The first line of every LFS pointer file.
pub const POINTER_VERSION: &str = "version https://git-lfs.github.com/spec/v1";

/// Whether `.gitattributes` text sends any path through the LFS filter.
pub fn uses_lfs(attributes: &str) -> bool {
    !tracked_patterns(attributes).is_empty()
}

/// The patterns `.gitattributes` gives `filter=lfs`, in file order.
pub fn tracked_patterns(attributes: &str) -> Vec<String> {
    attributes
        .lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            let pattern = parts.next()?;
            parts
                .any(|a| a == "filter=lfs")
                .then(|| pattern.to_string())
        })
        .collect()
}

/// The `.gitattributes` pattern for one file (spaces escaped as git's attribute syntax wants).
pub fn file_pattern(path: &str) -> String {
    path.replace(' ', "[[:space:]]")
}

/// The pattern for every file with `path`'s extension, if it has one.
pub fn extension_pattern(path: &str) -> Option<String> {
    let name = path.rsplit('/').next()?;
    let (stem, ext) = name.rsplit_once('.')?;
    (!stem.is_empty() && !ext.is_empty()).then(|| format!("*.{ext}"))
}

/// An LFS pointer: what git stores in place of the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pointer {
    pub oid: String,
    pub size: u64,
}

/// Reads a pointer file; anything else (real content) is `None`.
pub fn parse_pointer(bytes: &[u8]) -> Option<Pointer> {
    if bytes.len() > 1024 {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let mut lines = text.lines();
    if lines.next()? != POINTER_VERSION {
        return None;
    }
    let mut oid = None;
    let mut size = None;
    for l in lines {
        if let Some(o) = l.strip_prefix("oid sha256:") {
            oid = Some(o.to_string());
        } else if let Some(s) = l.strip_prefix("size ") {
            size = s.parse().ok();
        }
    }
    Some(Pointer {
        oid: oid?,
        size: size?,
    })
}

/// The pointers on each side of a patch that only changes an LFS pointer: `(old, new)`, a side
/// `None` when the file was added or deleted. `None` when the patch is not a pointer change.
pub fn pointer_change(patch: &str) -> Option<(Option<Pointer>, Option<Pointer>)> {
    let side = |sign: char| {
        let body: String = patch
            .lines()
            .filter(|l| !l.starts_with("---") && !l.starts_with("+++"))
            .filter_map(|l| {
                let mut c = l.chars();
                match c.next() {
                    Some(x) if x == sign || x == ' ' => Some(format!("{}\n", c.as_str())),
                    _ => None,
                }
            })
            .collect();
        parse_pointer(body.as_bytes())
    };
    if !patch.contains(POINTER_VERSION) {
        return None;
    }
    let (old, new) = (side('-'), side('+'));
    (old.is_some() || new.is_some()).then_some((old, new))
}

/// Whether a file name is an image the preview can show.
pub fn is_image(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp", ".svg"]
        .iter()
        .any(|e| lower.ends_with(e))
}

/// One file from `git lfs ls-files --json`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct LfsFile {
    pub name: String,
    pub size: u64,
    #[serde(default)]
    pub checkout: bool,
    #[serde(default)]
    pub downloaded: bool,
    pub oid: String,
}

#[derive(Deserialize)]
struct FileList {
    #[serde(default)]
    files: Option<Vec<LfsFile>>,
}

pub fn parse_files(out: &[u8]) -> Result<Vec<LfsFile>, GitError> {
    let list: FileList = serde_json::from_slice(out).map_err(|e| GitError::Parse {
        what: "git lfs ls-files",
        detail: e.to_string(),
    })?;
    Ok(list.files.unwrap_or_default())
}

/// One lock from `git lfs locks --verify --json`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock {
    pub id: String,
    pub path: String,
    pub owner: String,
    /// Held by this user (`ours`) rather than someone else.
    pub ours: bool,
}

#[derive(Deserialize)]
struct RawLock {
    id: String,
    path: String,
    #[serde(default)]
    owner: Option<Owner>,
}

#[derive(Deserialize)]
struct Owner {
    name: String,
}

#[derive(Deserialize)]
struct Verified {
    #[serde(default)]
    ours: Vec<RawLock>,
    #[serde(default)]
    theirs: Vec<RawLock>,
}

pub fn parse_locks(out: &[u8]) -> Result<Vec<Lock>, GitError> {
    let v: Verified = serde_json::from_slice(out).map_err(|e| GitError::Parse {
        what: "git lfs locks",
        detail: e.to_string(),
    })?;
    let conv = |r: RawLock, ours: bool| Lock {
        id: r.id,
        path: r.path,
        owner: r.owner.map(|o| o.name).unwrap_or_default(),
        ours,
    };
    Ok(v.ours
        .into_iter()
        .map(|r| conv(r, true))
        .chain(v.theirs.into_iter().map(|r| conv(r, false)))
        .collect())
}

/// Whether a failed push was stopped by files someone else has locked (`LC_ALL=C` stderr).
pub fn is_locked_push_error(stderr: &str) -> bool {
    stderr.contains("Unable to push locked files") || stderr.contains("locked by")
}

/// A size in plain words: 999 B, 1.5 KB, 12.0 MB.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024. && u < UNITS.len() - 1 {
        v /= 1024.;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// Total size of the files under a folder (the local LFS store), skipping what cannot be read.
pub fn folder_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => folder_size(&e.path()),
            Ok(_) => e.metadata().map(|m| m.len()).unwrap_or(0),
            Err(_) => 0,
        })
        .sum()
}

impl Repo {
    /// `git lfs version`, or `None` when git-lfs is not installed.
    pub async fn lfs_version(&self) -> Option<String> {
        let out = self
            .git
            .run_async(["lfs", "version"], Mode::Background)
            .await
            .ok()?;
        Some(String::from_utf8_lossy(&out).trim().to_string())
    }

    /// Whether `.gitattributes` at the root sends files through LFS.
    pub fn uses_lfs(&self) -> bool {
        std::fs::read_to_string(self.root.join(".gitattributes")).is_ok_and(|a| uses_lfs(&a))
    }

    /// Whether git is set up to run the LFS filter (`git lfs install` was run, here or globally).
    pub async fn lfs_filter_ready(&self) -> bool {
        self.git
            .run_async(["config", "--get", "filter.lfs.process"], Mode::Background)
            .await
            .is_ok()
    }

    /// Sets up LFS's filter and hooks for this repository only.
    pub async fn lfs_install(&self) -> Result<(), GitError> {
        self.git
            .run_async(["lfs", "install", "--local"], Mode::User)
            .await
            .map(|_| ())
    }

    /// Tracks a pattern with LFS and stages `.gitattributes`.
    pub async fn lfs_track(&self, pattern: &str) -> Result<(), GitError> {
        self.git
            .run_async(["lfs", "track", "--", pattern], Mode::User)
            .await?;
        self.git
            .run_async(["add", "--", ".gitattributes"], Mode::User)
            .await
            .map(|_| ())
    }

    /// Stops tracking a pattern and stages `.gitattributes`.
    pub async fn lfs_untrack(&self, pattern: &str) -> Result<(), GitError> {
        self.git
            .run_async(["lfs", "untrack", "--", pattern], Mode::User)
            .await?;
        self.git
            .run_async(["add", "--", ".gitattributes"], Mode::User)
            .await
            .map(|_| ())
    }

    /// The LFS files at HEAD.
    pub async fn lfs_files(&self) -> Result<Vec<LfsFile>, GitError> {
        parse_files(
            &self
                .git
                .run_async(["lfs", "ls-files", "--json"], Mode::Background)
                .await?,
        )
    }

    /// Locks on the LFS server (a network read through git-lfs, never on a timer).
    pub async fn lfs_locks(&self) -> Result<Vec<Lock>, GitError> {
        parse_locks(
            &self
                .git
                .run_async(["lfs", "locks", "--verify", "--json"], Mode::Background)
                .await?,
        )
    }

    pub async fn lfs_lock(&self, path: &str) -> Result<(), GitError> {
        self.git
            .run_async(["lfs", "lock", "--", path], Mode::User)
            .await
            .map(|_| ())
    }

    /// Unlocks; `force` breaks someone else's lock.
    pub async fn lfs_unlock(&self, path: &str, force: bool) -> Result<(), GitError> {
        let mut a = vec!["lfs", "unlock"];
        if force {
            a.push("--force");
        }
        a.extend(["--", path]);
        self.git.run_async(a, Mode::User).await.map(|_| ())
    }

    /// Downloads the LFS files of the checked-out commit and puts them in place.
    pub async fn lfs_pull(&self, progress: &super::runner::Progress) -> Result<(), GitError> {
        self.git
            .run_streaming_async(["lfs", "pull"], Mode::User, progress)
            .await
            .map(|_| ())
    }

    /// Deletes old local LFS files that are pushed and not needed by recent commits.
    pub async fn lfs_prune(&self) -> Result<(), GitError> {
        self.git
            .run_async(["lfs", "prune"], Mode::User)
            .await
            .map(|_| ())
    }

    /// The local LFS store (`<common git dir>/lfs/objects`).
    pub async fn lfs_store(&self) -> Result<PathBuf, GitError> {
        let out = self
            .git
            .run_async(
                ["rev-parse", "--path-format=absolute", "--git-common-dir"],
                Mode::Background,
            )
            .await?;
        Ok(PathBuf::from(String::from_utf8_lossy(&out).trim()).join("lfs/objects"))
    }

    /// The real content of an LFS file at a revision: the blob, smudged by `git lfs smudge` when
    /// it is a pointer (which may download it). A blob that is not a pointer is returned as is.
    pub async fn lfs_content(&self, rev: &str, path: &str) -> Result<Vec<u8>, GitError> {
        let blob = self
            .git
            .run_async(
                [
                    "cat-file".to_string(),
                    "blob".into(),
                    format!("{rev}:{path}"),
                ],
                Mode::Background,
            )
            .await?;
        if parse_pointer(&blob).is_none() {
            return Ok(blob);
        }
        self.git
            .run_with_input_async(["lfs", "smudge", "--", path], Mode::Background, Some(&blob))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    const PTR: &str = "version https://git-lfs.github.com/spec/v1\n\
oid sha256:1da516998f3deef4ebd2f2ab0fb0c7943750c25523bee36695b6ff8174da9037\nsize 3000\n";

    #[test]
    fn reads_attributes_pointers_and_patches() {
        let attrs = "# c\n*.bin filter=lfs diff=lfs merge=lfs -text\n*.txt text\nbig[[:space:]]file.psd filter=lfs\n";
        assert!(uses_lfs(attrs));
        assert_eq!(tracked_patterns(attrs), ["*.bin", "big[[:space:]]file.psd"]);
        assert!(!uses_lfs("*.txt text eol=lf\n# *.bin filter=lfs\n"));
        assert_eq!(file_pattern("a b/c.psd"), "a[[:space:]]b/c.psd");
        assert_eq!(extension_pattern("art/x.PSD").as_deref(), Some("*.PSD"));
        assert_eq!(extension_pattern(".env"), None);
        assert_eq!(extension_pattern("Makefile"), None);

        let p = parse_pointer(PTR.as_bytes()).unwrap();
        assert_eq!(p.size, 3000);
        assert!(p.oid.starts_with("1da5"));
        assert!(parse_pointer(b"hello").is_none());
        assert!(parse_pointer(&[0u8; 2000]).is_none());

        let patch = "diff --git a/x.bin b/x.bin\nindex 1..2 100644\n--- a/x.bin\n+++ b/x.bin\n@@ -1,3 +1,3 @@\n \
version https://git-lfs.github.com/spec/v1\n-oid sha256:aaa\n-size 10\n+oid sha256:bbb\n+size 20\n";
        let (old, new) = pointer_change(patch).unwrap();
        assert_eq!(old.unwrap().size, 10);
        assert_eq!(new.unwrap().oid, "bbb");
        let added = "--- /dev/null\n+++ b/x.bin\n@@ -0,0 +1,3 @@\n+version https://git-lfs.github.com/spec/v1\n+oid sha256:c\n+size 3\n";
        let (old, new) = pointer_change(added).unwrap();
        assert!(old.is_none() && new.is_some());
        assert!(pointer_change("+plain\n").is_none());
        assert!(is_image("a/B.PNG") && !is_image("a.bin"));
        assert_eq!(human_size(999), "999 B");
        assert_eq!(human_size(1536), "1.5 KB");
    }

    #[test]
    fn parses_json_outputs() {
        let files = br#"{"files":[{"name":"x.bin","size":3000,"checkout":true,"downloaded":true,"oid_type":"sha256","oid":"1da5","version":"https://git-lfs.github.com/spec/v1"}]}"#;
        let f = parse_files(files).unwrap();
        assert_eq!(f[0].name, "x.bin");
        assert!(f[0].downloaded);
        assert!(parse_files(br#"{"files":null}"#).unwrap().is_empty());
        let locks = br#"{"ours":[{"id":"1","path":"a.psd","owner":{"name":"me"},"locked_at":"2026-12-14T10:00:00Z"}],"theirs":[{"id":"2","path":"b c.psd","owner":{"name":"Sam"},"locked_at":"2026-12-14T10:00:00Z"}]}"#;
        let l = parse_locks(locks).unwrap();
        assert_eq!(l.len(), 2);
        assert!(l[0].ours && !l[1].ours);
        assert_eq!(l[1].owner, "Sam");
        assert!(
            parse_locks(br#"{"ours":[],"theirs":[]}"#)
                .unwrap()
                .is_empty()
        );
        assert!(parse_locks(b"nonsense").is_err());
        assert!(is_locked_push_error(
            "Unable to push locked files:\n* b.psd - Sam\n"
        ));
    }

    /// Fences git-lfs into the temp repo: `--local` install, no global hooks or config.
    fn lfs_repo(dir: &Path) -> Option<Repo> {
        let repo = user_repo(dir);
        if repo.lfs_version().wait().is_none() {
            eprintln!("SKIPPED: git-lfs is not installed on this machine");
            return None;
        }
        Some(repo)
    }

    #[test]
    fn track_untrack_install_and_smudge_in_a_temp_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("r");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        let Some(repo) = lfs_repo(&dir) else {
            return;
        };
        assert!(!repo.uses_lfs());
        assert!(
            !repo.lfs_filter_ready().wait(),
            "global config is fenced off"
        );
        repo.lfs_install().wait().unwrap();
        assert!(repo.lfs_filter_ready().wait());

        repo.lfs_track("*.bin").wait().unwrap();
        repo.lfs_track(&file_pattern("big file.dat"))
            .wait()
            .unwrap();
        assert!(repo.uses_lfs());
        let attrs = std::fs::read_to_string(dir.join(".gitattributes")).unwrap();
        assert!(attrs.contains("*.bin filter=lfs"), "{attrs}");
        assert!(
            attrs.contains("big[[:space:]]file.dat filter=lfs"),
            "{attrs}"
        );
        let staged = git(&dir, &["diff", "--cached", "--name-only"]);
        assert!(staged.contains(".gitattributes"), "staged after track");

        let content: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(dir.join("x.bin"), &content).unwrap();
        git(&dir, &["add", "x.bin"]);
        git(&dir, &["commit", "-q", "-m", "lfs file"]);
        // Git stores the pointer; the work tree and the smudged content are the real bytes.
        let blob = git(&dir, &["cat-file", "blob", "HEAD:x.bin"]);
        let p = parse_pointer(blob.as_bytes()).expect("stored as a pointer");
        assert_eq!(p.size, 5000);
        assert_eq!(repo.lfs_content("HEAD", "x.bin").wait().unwrap(), content);
        let files = repo.lfs_files().wait().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "x.bin");
        assert!(folder_size(&repo.lfs_store().wait().unwrap()) >= 5000);

        // A commit's patch for the file is a pointer change.
        let id = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        let patch = repo
            .patch(&crate::git::diff::PatchSource::Commit {
                id,
                file: crate::git::diff::ChangedFile {
                    status: 'A',
                    path: "x.bin".into(),
                    old_path: None,
                },
            })
            .wait()
            .unwrap();
        let (_, new) = pointer_change(&patch).expect("pointer patch");
        assert_eq!(new.unwrap().size, 5000);

        repo.lfs_untrack("*.bin").wait().unwrap();
        let attrs = std::fs::read_to_string(dir.join(".gitattributes")).unwrap();
        assert!(!attrs.contains("*.bin"), "{attrs}");
        repo.lfs_prune().wait().unwrap();
    }
}
