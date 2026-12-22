//! What one AI call sends, and the privacy filter every feature shares
//! (`rulebook/network-and-privacy.md`). The filter is pure ([`filter`]); [`staged`] reads the
//! staged changes through the repository's `Runner`. Nothing here is ever logged.

use serde::Serialize;

use crate::ai::secrets;
use crate::git::repo::Repo;
use crate::git::{GitError, Mode};

/// Size limits, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// A file whose diff is larger is skipped.
    pub file: usize,
    /// A lockfile whose diff is larger is replaced by "lockfile changed: N lines".
    pub lockfile: usize,
    /// The whole call; past it the largest files are cut to their stat line.
    pub total: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            file: 256 * 1024,
            lockfile: 50 * 1024,
            total: 200 * 1024,
        }
    }
}

/// One file's change as read from git, before filtering.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    /// The unified diff text (empty for a binary file).
    pub diff: String,
    pub binary: bool,
    /// Matched by `git check-ignore --no-index`.
    pub ignored: bool,
    pub added: usize,
    pub removed: usize,
}

/// Why a file was not sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "reason", content = "detail")]
pub enum SkipReason {
    Ignored,
    Binary,
    LfsPointer,
    TooLarge,
    /// The path or a line looks like a secret; the detail is the kind, never the text.
    Secret(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Skipped {
    pub path: String,
    #[serde(flatten)]
    pub reason: SkipReason,
}

/// A file that is sent, and how.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Sent {
    pub path: String,
    pub bytes: usize,
    /// Only its stat line went (a large lockfile, or cut to fit the total).
    pub summarised: bool,
}

/// What a call will send: the files, the skipped ones with reasons, and the data text itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Prepared {
    pub files: Vec<Sent>,
    pub skipped: Vec<Skipped>,
    /// The data block that goes on stdin after the task's instructions.
    #[serde(skip)]
    pub text: String,
}

impl Prepared {
    /// Something was held back as a secret: the preview shows again (plan, "Privacy filter").
    pub fn has_secret(&self) -> bool {
        self.skipped
            .iter()
            .any(|s| matches!(s.reason, SkipReason::Secret(_)))
    }
    pub fn bytes(&self) -> usize {
        self.text.len()
    }
}

fn is_lockfile(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    matches!(
        name,
        "Cargo.lock"
            | "package-lock.json"
            | "yarn.lock"
            | "pnpm-lock.yaml"
            | "bun.lock"
            | "bun.lockb"
            | "composer.lock"
            | "Gemfile.lock"
            | "poetry.lock"
            | "go.sum"
            | "packages.lock.json"
    ) || name.ends_with(".lock")
}

fn stat_line(f: &FileChange) -> String {
    format!(
        "{} | +{} -{} (diff not included)\n",
        f.path, f.added, f.removed
    )
}

/// Applies the privacy filter and the limits. Order: ignored, binary, LFS pointer, secret path,
/// secret line, oversize, lockfile; then the largest files are cut to their stat line until the
/// total fits.
pub fn filter(files: Vec<FileChange>, limits: &Limits) -> Prepared {
    let mut kept: Vec<(FileChange, bool)> = Vec::new();
    let mut skipped = Vec::new();
    for f in files {
        let reason = if f.ignored {
            Some(SkipReason::Ignored)
        } else if f.binary {
            Some(SkipReason::Binary)
        } else if f
            .diff
            .contains("version https://git-lfs.github.com/spec/v1")
        {
            Some(SkipReason::LfsPointer)
        } else if secrets::secret_path(&f.path) {
            Some(SkipReason::Secret("secret file name".into()))
        } else if let Some(kind) = secrets::scan(&f.diff) {
            Some(SkipReason::Secret(kind.into()))
        } else if f.diff.len() > limits.file && !is_lockfile(&f.path) {
            Some(SkipReason::TooLarge)
        } else {
            None
        };
        match reason {
            Some(reason) => skipped.push(Skipped {
                path: f.path.clone(),
                reason,
            }),
            None => {
                let summarise = is_lockfile(&f.path) && f.diff.len() > limits.lockfile;
                kept.push((f, summarise));
            }
        }
    }
    let size = |k: &[(FileChange, bool)]| -> usize {
        k.iter()
            .map(|(f, s)| if *s { stat_line(f).len() } else { f.diff.len() })
            .sum()
    };
    while size(&kept) > limits.total {
        let Some(largest) = kept
            .iter_mut()
            .filter(|(_, s)| !*s)
            .max_by_key(|(f, _)| f.diff.len())
        else {
            break;
        };
        largest.1 = true;
    }
    let mut text = String::new();
    let mut sent = Vec::new();
    for (f, summarised) in &kept {
        let part = if *summarised {
            stat_line(f)
        } else {
            f.diff.clone()
        };
        sent.push(Sent {
            path: f.path.clone(),
            bytes: part.len(),
            summarised: *summarised,
        });
        text.push_str(&part);
        if !text.ends_with('\n') {
            text.push('\n');
        }
    }
    Prepared {
        files: sent,
        skipped,
        text,
    }
}

/// The staged changes, one [`FileChange`] per file, read with `git diff --staged`.
pub async fn staged(repo: &Repo) -> Result<Vec<FileChange>, GitError> {
    changes(repo, &["--staged"]).await
}

/// The changes `git diff <spec>` shows (`--staged`, `A B`, `HEAD`), one [`FileChange`] per
/// file. Binary and ignored files are listed but never read.
pub async fn changes(repo: &Repo, spec: &[&str]) -> Result<Vec<FileChange>, GitError> {
    // numstat -z: "added\tremoved\tpath\0", "-\t-\tpath" for binary.
    let mut args: Vec<&str> = vec!["diff"];
    args.extend_from_slice(spec);
    args.extend(["--numstat", "-z", "--no-renames", "--no-ext-diff"]);
    let out = repo.git.run_async(args, Mode::Background).await?;
    let mut files = Vec::new();
    for rec in out.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let rec = String::from_utf8_lossy(rec);
        let mut parts = rec.splitn(3, '\t');
        let (a, r, path) = (
            parts.next().unwrap_or(""),
            parts.next().unwrap_or(""),
            parts.next().unwrap_or("").to_string(),
        );
        if path.is_empty() {
            continue;
        }
        let binary = a == "-" && r == "-";
        files.push(FileChange {
            added: a.parse().unwrap_or(0),
            removed: r.parse().unwrap_or(0),
            binary,
            path,
            ..FileChange::default()
        });
    }
    mark_ignored(repo, &mut files).await?;
    for f in files.iter_mut().filter(|f| !f.binary && !f.ignored) {
        let mut a: Vec<&str> = vec!["diff"];
        a.extend_from_slice(spec);
        a.extend(["--no-color", "--no-ext-diff", "--no-renames", "--", &f.path]);
        let diff = repo.git.run_async(a, Mode::Background).await?;
        f.diff = String::from_utf8_lossy(&diff).into_owned();
    }
    Ok(files)
}

/// The changes one commit made, against its first parent (or nothing, for a root commit).
pub async fn commit_changes(repo: &Repo, rev: &str) -> Result<Vec<FileChange>, GitError> {
    let parent = format!("{rev}~1");
    let has_parent = repo
        .git
        .run_accepting_with_input_async(
            [
                "rev-parse",
                "--verify",
                "-q",
                &format!("{parent}^{{commit}}"),
            ],
            Mode::Background,
            None,
            &[0, 1],
        )
        .await
        .map(|o| !o.is_empty())
        .unwrap_or(false);
    if has_parent {
        changes(repo, &[&parent, rev]).await
    } else {
        let empty = repo
            .git
            .run_with_input_async(
                ["hash-object", "-t", "tree", "--stdin"],
                Mode::Background,
                Some(b""),
            )
            .await?;
        let empty = String::from_utf8_lossy(&empty).trim().to_string();
        changes(repo, &[&empty, rev]).await
    }
}

/// Subjects and bodies of the commits in `range` (`A..B`), newest first, as plain text.
pub async fn messages(repo: &Repo, range: &str, max: usize) -> Result<String, GitError> {
    let out = repo
        .git
        .run_async(
            [
                "log",
                "--no-color",
                &format!("-{max}"),
                "--format=%h %s%n%b%x1e",
                range,
                "--",
            ],
            Mode::Background,
        )
        .await?;
    Ok(String::from_utf8_lossy(&out)
        .split('\u{1e}')
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n"))
}

/// Sets `ignored` on files git's ignore rules match, tracked or not.
pub(crate) async fn mark_ignored(repo: &Repo, files: &mut [FileChange]) -> Result<(), GitError> {
    if files.is_empty() {
        return Ok(());
    }
    let mut input = Vec::new();
    for f in files.iter() {
        input.extend_from_slice(f.path.as_bytes());
        input.push(0);
    }
    // Exit 1 means nothing matched.
    let out = repo
        .git
        .run_accepting_with_input_async(
            ["check-ignore", "-z", "--stdin", "--no-index"],
            Mode::Background,
            Some(&input),
            &[0, 1],
        )
        .await?;
    for p in out.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let p = String::from_utf8_lossy(p);
        if let Some(f) = files.iter_mut().find(|f| f.path == p) {
            f.ignored = true;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn change(path: &str, diff: &str) -> FileChange {
        FileChange {
            path: path.into(),
            diff: diff.into(),
            added: diff.lines().count(),
            ..FileChange::default()
        }
    }

    #[test]
    fn every_skip_reason() {
        let files = vec![
            change("src/a.rs", "+fn a() {}\n"),
            FileChange {
                ignored: true,
                ..change("build/out.txt", "+x\n")
            },
            FileChange {
                binary: true,
                ..change("logo.png", "")
            },
            change(
                "big.bin.txt",
                "+oid sha256:1\n+version https://git-lfs.github.com/spec/v1\n",
            ),
            change(".env", "+PASSWORD=hunter2\n"),
            change("src/keys.rs", "+-----BEGIN RSA PRIVATE KEY-----\n"),
            change("huge.txt", &"+x\n".repeat(100)),
        ];
        let limits = Limits {
            file: 200,
            lockfile: 50,
            total: 10_000,
        };
        let p = filter(files, &limits);
        assert_eq!(p.files.len(), 1);
        assert_eq!(p.files[0].path, "src/a.rs");
        let reasons: Vec<_> = p
            .skipped
            .iter()
            .map(|s| (s.path.as_str(), &s.reason))
            .collect();
        assert_eq!(
            reasons,
            vec![
                ("build/out.txt", &SkipReason::Ignored),
                ("logo.png", &SkipReason::Binary),
                ("big.bin.txt", &SkipReason::LfsPointer),
                (".env", &SkipReason::Secret("secret file name".into())),
                ("src/keys.rs", &SkipReason::Secret("private key".into())),
                ("huge.txt", &SkipReason::TooLarge),
            ]
        );
        assert!(p.has_secret());
        assert!(!p.text.contains("hunter2"));
        assert!(!p.text.contains("PRIVATE KEY"));
    }

    #[test]
    fn a_large_lockfile_is_its_stat_line_and_the_total_cuts_the_largest_first() {
        let lock = change("Cargo.lock", &"+line\n".repeat(50));
        let small = change("a.rs", "+a\n");
        let big = change("b.rs", &"+bbbbbbbb\n".repeat(30));
        let limits = Limits {
            file: 100_000,
            lockfile: 100,
            total: 150,
        };
        let p = filter(vec![lock, small, big], &limits);
        assert!(
            p.files
                .iter()
                .find(|f| f.path == "Cargo.lock")
                .unwrap()
                .summarised
        );
        assert!(
            p.files
                .iter()
                .find(|f| f.path == "b.rs")
                .unwrap()
                .summarised
        );
        assert!(
            !p.files
                .iter()
                .find(|f| f.path == "a.rs")
                .unwrap()
                .summarised
        );
        assert!(p.text.contains("Cargo.lock | +50 -0 (diff not included)"));
        assert!(p.text.contains("+a\n"));
        assert!(p.bytes() <= 150);
    }

    #[test]
    fn staged_reads_diffs_and_marks_binary_and_ignored() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("r");
        std::fs::create_dir(&d).unwrap();
        init(&d);
        std::fs::write(d.join(".gitignore"), "*.log\n").unwrap();
        std::fs::write(d.join("a.txt"), "hello\n").unwrap();
        std::fs::write(d.join("b.bin"), [0u8, 1, 2, 0, 9]).unwrap();
        std::fs::write(d.join("x.log"), "tracked anyway\n").unwrap();
        git(&d, &["add", ".gitignore", "a.txt", "b.bin"]);
        git(&d, &["add", "-f", "x.log"]);
        let repo = user_repo(&d);
        let files = staged(&repo).wait().unwrap();
        let get = |p: &str| files.iter().find(|f| f.path == p).unwrap();
        assert!(get("a.txt").diff.contains("+hello"));
        assert!(get("b.bin").binary);
        assert!(get("x.log").ignored);
        assert!(
            get("x.log").diff.is_empty(),
            "an ignored file is never read"
        );
        let p = filter(files, &Limits::default());
        assert!(p.text.contains("+hello"));
        assert!(!p.text.contains("tracked anyway"));
        // A commit's changes, root included, and its message.
        git(
            &d,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@e",
                "commit",
                "-q",
                "-m",
                "First\n\nWhy it is.",
            ],
        );
        let c = commit_changes(&repo, "HEAD").wait().unwrap();
        assert!(
            c.iter()
                .any(|f| f.path == "a.txt" && f.diff.contains("+hello"))
        );
        let m = messages(&repo, "HEAD", 5).wait().unwrap();
        assert!(m.contains("First") && m.contains("Why it is."));
    }
}
