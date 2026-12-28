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
        // Not `-m --first-parent`: diff-tree ignores the second and lists every parent's changes.
        "--diff-merges=first-parent",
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
    /// One file's whole content at a revision (browsing a commit's files), shown as added.
    Blob { rev: String, path: String },
}

/// Where one side of a diff's whole file is read from, for syntax colours (decisions/syntax-colours.md,
/// D2): a revision's blob (empty `rev`: the staging area), the working tree, or nothing (an added
/// file's old side).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Side {
    Rev { rev: String, path: String },
    WorkTree(String),
    Nothing,
}

impl PatchSource {
    /// The old and new sides of the file this patch compares.
    pub fn sides(&self) -> (Side, Side) {
        let rev = |r: &str, p: &str| Side::Rev {
            rev: r.to_string(),
            path: p.to_string(),
        };
        let old_of = |f: &ChangedFile| f.old_path.clone().unwrap_or_else(|| f.path.clone());
        let added = |f: &ChangedFile| f.status == 'A';
        let gone = |f: &ChangedFile| f.status == 'D';
        match self {
            PatchSource::Commit { id, file } => (
                if added(file) {
                    Side::Nothing
                } else {
                    rev(&format!("{id}^"), &old_of(file))
                },
                if gone(file) {
                    Side::Nothing
                } else {
                    rev(id, &file.path)
                },
            ),
            PatchSource::Compare { id, file } => {
                (rev(id, &old_of(file)), Side::WorkTree(file.path.clone()))
            }
            // The pull request's own changes start where its head left the base; the base's tip
            // is close enough for colours.
            PatchSource::Range { base, head, file } => (
                if added(file) {
                    Side::Nothing
                } else {
                    rev(base, &old_of(file))
                },
                if gone(file) {
                    Side::Nothing
                } else {
                    rev(head, &file.path)
                },
            ),
            PatchSource::Between { from, to, file } => (
                if added(file) {
                    Side::Nothing
                } else {
                    rev(from, &old_of(file))
                },
                if gone(file) {
                    Side::Nothing
                } else {
                    rev(to, &file.path)
                },
            ),
            PatchSource::Unstaged { path } => (rev("", path), Side::WorkTree(path.clone())),
            PatchSource::Staged { path } => (rev("HEAD", path), rev("", path)),
            PatchSource::Untracked { path } => (Side::Nothing, Side::WorkTree(path.clone())),
            PatchSource::Blob { rev: r, path } => (Side::Nothing, rev(r, path)),
        }
    }

    /// Arguments for the patch, and whether exit code 1 also means success (`--no-index` exits 1
    /// when the files differ).
    /// The file the patch is about.
    pub fn path(&self) -> &str {
        match self {
            PatchSource::Commit { file, .. }
            | PatchSource::Compare { file, .. }
            | PatchSource::Range { file, .. }
            | PatchSource::Between { file, .. } => &file.path,
            PatchSource::Unstaged { path }
            | PatchSource::Staged { path }
            | PatchSource::Untracked { path }
            | PatchSource::Blob { path, .. } => path,
        }
    }

    /// The patch arguments with `context` lines around each change instead of git's 3 (the
    /// diff's "Whole file" shows everything by asking for more context than any file has), and
    /// the whitespace the diff ignores (`-w` and the like), each flag its own argument after the
    /// subcommand.
    pub fn args_with(&self, context: Option<u32>, ws: Whitespace) -> (Vec<String>, bool) {
        let (mut a, ok) = self.args();
        if matches!(self, PatchSource::Blob { .. }) {
            return (a, ok); // Read with `cat-file`, not a diff.
        }
        // After `-c core.quotepath=false <subcommand>`.
        let at = a.len().min(3);
        let mut extra: Vec<String> = context
            .map(|n| format!("--unified={n}"))
            .into_iter()
            .collect();
        extra.extend(ws.flags().iter().map(|f| f.to_string()));
        a.splice(at..at, extra);
        (a, ok)
    }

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
            // Read by `Repo::patch` with `cat-file`; shown as a wholly added file.
            PatchSource::Blob { rev, path } => {
                a.extend(["cat-file".into(), "blob".into(), format!("{rev}:{path}")]);
            }
        }
        (a, one_ok)
    }
}

/// Which whitespace differences a diff leaves out, remembered per repository. Each maps to one
/// `git diff` flag; ignoring all whitespace (`-w`) is the toggle in the diff header, the rest sit
/// under its More menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Whitespace {
    /// `--ignore-all-space` (`-w`).
    pub all: bool,
    /// `--ignore-space-change` (`-b`).
    pub space_change: bool,
    /// `--ignore-blank-lines`.
    pub blank_lines: bool,
    /// `--ignore-cr-at-eol`.
    pub cr_at_eol: bool,
}

impl Whitespace {
    /// The `git diff` flags, in a fixed order.
    pub fn flags(&self) -> Vec<&'static str> {
        [
            (self.all, "--ignore-all-space"),
            (self.space_change, "--ignore-space-change"),
            (self.blank_lines, "--ignore-blank-lines"),
            (self.cr_at_eol, "--ignore-cr-at-eol"),
        ]
        .into_iter()
        .filter_map(|(on, f)| on.then_some(f))
        .collect()
    }

    /// Whether anything is ignored: the shown patch is then not the real change, so it must not
    /// be staged from by hunk or line.
    pub fn any(&self) -> bool {
        self.all || self.space_change || self.blank_lines || self.cr_at_eol
    }
}

/// Git understands `/dev/null` as "no file" on every platform, Windows included.
const NULL_FILE: &str = "/dev/null";

/// Splits NUL-terminated names (`-z` output), dropping the empty tail.
pub fn split_z(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect()
}

/// A patch showing `text` as one wholly added file, so the diff view can show a file's content
/// (browsing a commit's files). Line endings are kept as they are.
pub fn whole_file_patch(path: &str, text: &str) -> String {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let mut out = format!(
        "diff --git a/{path} b/{path}\nnew file mode 100644\n--- /dev/null\n+++ b/{path}\n"
    );
    if lines.is_empty() {
        return out;
    }
    out.push_str(&format!("@@ -0,0 +1,{} @@\n", lines.len()));
    for l in &lines {
        out.push('+');
        out.push_str(l);
    }
    if !text.ends_with('\n') {
        out.push_str("\n\\ No newline at end of file\n");
    }
    out
}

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

    #[test]
    fn split_z_and_whole_file_patch() {
        assert_eq!(split_z(b"a b\0dir/c\0"), ["a b", "dir/c"]);
        assert!(split_z(b"").is_empty());
        let p = whole_file_patch("x.txt", "one\ntwo");
        assert!(p.contains("@@ -0,0 +1,2 @@\n+one\n+two\n\\ No newline at end of file\n"));
        let fp = crate::git::patch::FilePatch::parse(&p).unwrap();
        assert_eq!(fp.hunks.len(), 1);
        assert_eq!(fp.hunks[0].lines.len(), 2);
        assert!(whole_file_patch("e", "").ends_with("+++ b/e\n"));
    }

    #[test]
    fn whole_file_asks_for_more_context() {
        let src = PatchSource::Unstaged { path: "a b".into() };
        let (a, _) = src.args_with(Some(100_000), Whitespace::default());
        assert_eq!(
            a,
            [
                "-c",
                "core.quotepath=false",
                "diff",
                "--unified=100000",
                "--patch",
                "--no-color",
                "--",
                "a b"
            ]
        );
        assert_eq!(src.args_with(None, Whitespace::default()), src.args());
        assert_eq!(src.path(), "a b");
    }

    #[test]
    fn whitespace_flags_follow_the_subcommand_as_their_own_arguments() {
        let ws = Whitespace {
            all: true,
            blank_lines: true,
            cr_at_eol: true,
            ..Default::default()
        };
        assert_eq!(
            ws.flags(),
            [
                "--ignore-all-space",
                "--ignore-blank-lines",
                "--ignore-cr-at-eol"
            ]
        );
        assert!(ws.any() && !Whitespace::default().any());
        let src = PatchSource::Staged { path: "-x".into() };
        let (a, _) = src.args_with(Some(5), ws);
        assert_eq!(
            &a[..7],
            [
                "-c",
                "core.quotepath=false",
                "diff",
                "--unified=5",
                "--ignore-all-space",
                "--ignore-blank-lines",
                "--ignore-cr-at-eol",
            ]
        );
        // The path stays after `--`.
        assert_eq!(&a[a.len() - 2..], ["--", "-x"]);
        let change = Whitespace {
            space_change: true,
            ..Default::default()
        };
        let commit = PatchSource::Commit {
            id: "abc".into(),
            file: ChangedFile {
                status: 'M',
                path: "f".into(),
                old_path: None,
            },
        };
        assert_eq!(commit.args_with(None, change).0[3], "--ignore-space-change");
        let blob = PatchSource::Blob {
            rev: "abc".into(),
            path: "f".into(),
        };
        assert_eq!(blob.args_with(None, ws), blob.args());
    }
}
