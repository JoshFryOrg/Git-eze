//! Changed files and patches: for a commit (against its first parent) or for the working tree.

use super::GitError;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    /// Git's status letter: A, M, D, R, C, T.
    pub status: char,
    pub path: String,
    /// The old path of a rename or copy.
    pub old_path: Option<String>,
}

/// `git diff-tree` arguments listing a commit's files against its first parent (a root commit
/// against the empty tree), renames detected.
pub fn commit_files_args(id: &str) -> Vec<String> {
    [
        "-c",
        "core.quotepath=false",
        "diff-tree",
        "--no-commit-id",
        "-r",
        "-z",
        "-M",
        "--name-status",
        "--root",
        "-m",
        "--first-parent",
        id,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Parses `--name-status -z`: `S\0path\0`, or `R100\0old\0new\0` for renames and copies.
pub fn parse_name_status(bytes: &[u8]) -> Result<Vec<ChangedFile>, GitError> {
    let mut fields = bytes
        .split(|&b| b == 0)
        .filter(|f| !f.is_empty())
        .map(|f| String::from_utf8_lossy(f).into_owned());
    let mut out = Vec::new();
    while let Some(code) = fields.next() {
        let status = code.chars().next().ok_or_else(|| bad(&code))?;
        if !"AMDRCTU".contains(status) {
            return Err(bad(&code));
        }
        let first = fields.next().ok_or_else(|| bad(&code))?;
        if status == 'R' || status == 'C' {
            let new = fields.next().ok_or_else(|| bad(&code))?;
            out.push(ChangedFile {
                status,
                path: new,
                old_path: Some(first),
            });
        } else {
            out.push(ChangedFile {
                status,
                path: first,
                old_path: None,
            });
        }
    }
    Ok(out)
}

/// Where a patch comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PatchSource {
    /// One file of a commit, against its first parent.
    Commit { id: String, file: ChangedFile },
    /// Index against the work tree.
    Unstaged { path: String },
    /// HEAD against the index.
    Staged { path: String },
    /// A file git does not track yet: shown as wholly added.
    Untracked { path: String },
    /// One file of a commit against the working tree ("compare with working directory").
    Compare { id: String, file: ChangedFile },
    /// One file of a pull request: `base...head`, what the head adds since it left the base.
    Range {
        base: String,
        head: String,
        file: ChangedFile,
    },
    /// One file compared between two revisions (`from` to `to`, both sides as they are).
    Between {
        from: String,
        to: String,
        file: ChangedFile,
    },
}

impl PatchSource {
    /// Arguments for the patch, and whether exit code 1 also means success (`--no-index` exits 1
    /// when the files differ).
    pub fn args(&self) -> (Vec<String>, bool) {
        let mut a: Vec<String> = ["-c", "core.quotepath=false"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let mut one_ok = false;
        match self {
            PatchSource::Commit { id, file } => {
                a.extend(
                    [
                        "show",
                        "--format=",
                        "--patch",
                        "-M",
                        "--first-parent",
                        "--no-color",
                        id.as_str(),
                        "--",
                    ]
                    .iter()
                    .map(|s| s.to_string()),
                );
                if let Some(old) = &file.old_path {
                    a.push(old.clone());
                }
                a.push(file.path.clone());
            }
            PatchSource::Compare { id, file } => {
                a.extend(
                    ["diff", "--patch", "-M", "--no-color", id.as_str(), "--"]
                        .iter()
                        .map(|s| s.to_string()),
                );
                if let Some(old) = &file.old_path {
                    a.push(old.clone());
                }
                a.push(file.path.clone());
            }
            PatchSource::Range { base, head, file } => {
                a.extend(
                    ["diff", "--patch", "-M", "--no-color"]
                        .iter()
                        .map(|s| s.to_string()),
                );
                a.push(format!("{base}...{head}"));
                a.push("--".into());
                if let Some(old) = &file.old_path {
                    a.push(old.clone());
                }
                a.push(file.path.clone());
            }
            PatchSource::Between { from, to, file } => {
                a.extend(
                    [
                        "diff",
                        "--patch",
                        "-M",
                        "--no-color",
                        from.as_str(),
                        to.as_str(),
                        "--",
                    ]
                    .iter()
                    .map(|s| s.to_string()),
                );
                if let Some(old) = &file.old_path {
                    a.push(old.clone());
                }
                a.push(file.path.clone());
            }
            PatchSource::Unstaged { path } => a.extend(
                ["diff", "--patch", "--no-color", "--", path]
                    .iter()
                    .map(|s| s.to_string()),
            ),
            PatchSource::Staged { path } => a.extend(
                [
                    "diff",
                    "--cached",
                    "--patch",
                    "-M",
                    "--no-color",
                    "--",
                    path,
                ]
                .iter()
                .map(|s| s.to_string()),
            ),
            PatchSource::Untracked { path } => {
                one_ok = true;
                a.extend(
                    [
                        "diff",
                        "--no-index",
                        "--patch",
                        "--no-color",
                        "--",
                        NULL_FILE,
                        path,
                    ]
                    .iter()
                    .map(|s| s.to_string()),
                );
            }
        }
        (a, one_ok)
    }
}

/// Git understands `/dev/null` as "no file" on every platform, Windows included.
const NULL_FILE: &str = "/dev/null";

fn bad(detail: &str) -> GitError {
    GitError::Parse {
        what: "name-status",
        detail: detail.chars().take(200).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_renamed_entries() {
        let f =
            parse_name_status(b"M\0src/a b.rs\0R087\0old.txt\0new.txt\0A\0n\xc3\xa4me\0D\0gone\0")
                .unwrap();
        assert_eq!(f.len(), 4);
        assert_eq!(
            f[0],
            ChangedFile {
                status: 'M',
                path: "src/a b.rs".into(),
                old_path: None
            }
        );
        assert_eq!(f[1].path, "new.txt");
        assert_eq!(f[1].old_path.as_deref(), Some("old.txt"));
        assert_eq!(f[2].path, "näme");
        assert_eq!(f[3].status, 'D');
    }

    #[test]
    fn rejects_truncated_input() {
        assert!(parse_name_status(b"R100\0only-one\0").is_err());
        assert!(parse_name_status(b"Z\0x\0").is_err());
    }

    #[test]
    fn untracked_patch_tolerates_exit_one() {
        let (args, one_ok) = PatchSource::Untracked { path: "-x".into() }.args();
        assert!(one_ok);
        assert_eq!(
            args.iter().rev().take(3).collect::<Vec<_>>(),
            ["-x", NULL_FILE, "--"]
        );
    }
}
