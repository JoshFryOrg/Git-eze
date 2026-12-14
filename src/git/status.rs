//! Parser for `git status --porcelain=v2 -z --branch --untracked-files=all`.

use super::GitError;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BranchInfo {
    /// `None` on an unborn branch (`(initial)`).
    pub oid: Option<String>,
    /// `None` when HEAD is detached.
    pub head: Option<String>,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
}

/// One side (index or work tree) of a file's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Unmodified,
    Modified,
    TypeChanged,
    Added,
    Deleted,
    Renamed,
    Copied,
}

impl Change {
    fn from_byte(b: u8) -> Self {
        match b {
            b'M' => Change::Modified,
            b'T' => Change::TypeChanged,
            b'A' => Change::Added,
            b'D' => Change::Deleted,
            b'R' => Change::Renamed,
            b'C' => Change::Copied,
            _ => Change::Unmodified,
        }
    }

    pub fn letter(self) -> &'static str {
        match self {
            Change::Unmodified => " ",
            Change::Modified => "M",
            Change::TypeChanged => "T",
            Change::Added => "A",
            Change::Deleted => "D",
            Change::Renamed => "R",
            Change::Copied => "C",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileState {
    Tracked {
        index: Change,
        worktree: Change,
    },
    Untracked,
    Ignored,
    /// Unmerged; the two letters are git's `XY` (e.g. `UU`, `AA`, `DU`).
    Conflicted {
        code: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEntry {
    pub path: String,
    /// The source path of a rename or copy.
    pub orig_path: Option<String>,
    pub state: FileState,
}

impl FileEntry {
    pub fn is_staged(&self) -> bool {
        matches!(self.state, FileState::Tracked { index, .. } if index != Change::Unmodified)
    }

    pub fn is_unstaged(&self) -> bool {
        match self.state {
            FileState::Tracked { worktree, .. } => worktree != Change::Unmodified,
            FileState::Untracked | FileState::Conflicted { .. } => true,
            FileState::Ignored => false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub branch: BranchInfo,
    pub files: Vec<FileEntry>,
    /// Submodules with changed or untracked files inside them (the `sub` field `S?MU` / `S??U`).
    pub dirty_submodules: Vec<String>,
}

/// Whether a porcelain v2 `sub` field (`N...` or `S<c><m><u>`) says a submodule has changes inside.
pub fn sub_is_dirty(sub: &str) -> bool {
    let b = sub.as_bytes();
    b.len() == 4 && b[0] == b'S' && (b[2] == b'M' || b[3] == b'U')
}

impl Status {
    pub fn staged(&self) -> impl Iterator<Item = &FileEntry> {
        self.files.iter().filter(|f| f.is_staged())
    }
    pub fn unstaged(&self) -> impl Iterator<Item = &FileEntry> {
        self.files.iter().filter(|f| f.is_unstaged())
    }

    /// Changed files as (modified, added, deleted), one count per file, for the working-tree row.
    pub fn counts(&self) -> (usize, usize, usize) {
        let (mut m, mut a, mut d) = (0, 0, 0);
        for f in &self.files {
            match f.state {
                FileState::Ignored => {}
                FileState::Untracked => a += 1,
                FileState::Tracked { index, worktree } => {
                    if index == Change::Deleted || worktree == Change::Deleted {
                        d += 1;
                    } else if index == Change::Added {
                        a += 1;
                    } else {
                        m += 1;
                    }
                }
                FileState::Conflicted { .. } => m += 1,
            }
        }
        (m, a, d)
    }
}

/// The arguments that produce what [`parse`] reads.
pub const ARGS: &[&str] = &[
    "-c",
    "core.quotepath=false",
    "status",
    "--porcelain=v2",
    "-z",
    "--branch",
    "--untracked-files=all",
];

pub fn parse(bytes: &[u8]) -> Result<Status, GitError> {
    let mut status = Status::default();
    let mut records = bytes.split(|&b| b == 0).filter(|r| !r.is_empty());
    while let Some(rec) = records.next() {
        let line = std::str::from_utf8(rec).map_err(|_| bad("status", "non-UTF-8 record"))?;
        if let Some(header) = line.strip_prefix("# ") {
            parse_header(header, &mut status.branch)?;
            continue;
        }
        let kind = line.as_bytes()[0];
        match kind {
            b'1' => {
                // 1 XY sub mH mI mW hH hI path
                let f = fields(line, 9)?;
                if sub_is_dirty(f[2]) {
                    status.dirty_submodules.push(f[8].to_string());
                }
                status.files.push(FileEntry {
                    path: f[8].to_string(),
                    orig_path: None,
                    state: tracked(f[1])?,
                });
            }
            b'2' => {
                // 2 XY sub mH mI mW hH hI Xscore path NUL origPath
                let f = fields(line, 10)?;
                if sub_is_dirty(f[2]) {
                    status.dirty_submodules.push(f[9].to_string());
                }
                let orig = records
                    .next()
                    .ok_or_else(|| bad("status", "rename missing origin"))?;
                status.files.push(FileEntry {
                    path: f[9].to_string(),
                    orig_path: Some(String::from_utf8_lossy(orig).into_owned()),
                    state: tracked(f[1])?,
                });
            }
            b'u' => {
                // u XY sub m1 m2 m3 mW h1 h2 h3 path
                let f = fields(line, 11)?;
                status.files.push(FileEntry {
                    path: f[10].to_string(),
                    orig_path: None,
                    state: FileState::Conflicted {
                        code: f[1].to_string(),
                    },
                });
            }
            b'?' | b'!' => {
                let path = line.get(2..).ok_or_else(|| bad("status", line))?;
                status.files.push(FileEntry {
                    path: path.to_string(),
                    orig_path: None,
                    state: if kind == b'?' {
                        FileState::Untracked
                    } else {
                        FileState::Ignored
                    },
                });
            }
            _ => return Err(bad("status", line)),
        }
    }
    Ok(status)
}

fn parse_header(h: &str, b: &mut BranchInfo) -> Result<(), GitError> {
    let (key, value) = h.split_once(' ').unwrap_or((h, ""));
    match key {
        "branch.oid" => b.oid = (value != "(initial)").then(|| value.to_string()),
        "branch.head" => b.head = (value != "(detached)").then(|| value.to_string()),
        "branch.upstream" => b.upstream = Some(value.to_string()),
        "branch.ab" => {
            let mut it = value.split(' ');
            let a = it
                .next()
                .and_then(|s| s.strip_prefix('+'))
                .and_then(|s| s.parse().ok());
            let c = it
                .next()
                .and_then(|s| s.strip_prefix('-'))
                .and_then(|s| s.parse().ok());
            match (a, c) {
                (Some(a), Some(c)) => {
                    b.ahead = a;
                    b.behind = c;
                }
                _ => return Err(bad("status", h)),
            }
        }
        _ => {} // Later git versions may add headers (e.g. stash count); ignore them.
    }
    Ok(())
}

/// Splits into exactly `n` fields; the last one (a path) keeps any spaces.
fn fields(line: &str, n: usize) -> Result<Vec<&str>, GitError> {
    let f: Vec<&str> = line.splitn(n, ' ').collect();
    if f.len() == n {
        Ok(f)
    } else {
        Err(bad("status", line))
    }
}

fn tracked(xy: &str) -> Result<FileState, GitError> {
    let b = xy.as_bytes();
    if b.len() != 2 {
        return Err(bad("status", xy));
    }
    Ok(FileState::Tracked {
        index: Change::from_byte(b[0]),
        worktree: Change::from_byte(b[1]),
    })
}

fn bad(what: &'static str, detail: &str) -> GitError {
    GitError::Parse {
        what,
        detail: detail.chars().take(200).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "0123456789012345678901234567890123456789";

    #[test]
    fn parses_branch_headers() {
        let input = format!(
            "# branch.oid {H}\0# branch.head main\0# branch.upstream origin/main\0# branch.ab +2 -3\0"
        );
        let s = parse(input.as_bytes()).unwrap();
        assert_eq!(s.branch.oid.as_deref(), Some(H));
        assert_eq!(s.branch.head.as_deref(), Some("main"));
        assert_eq!(s.branch.upstream.as_deref(), Some("origin/main"));
        assert_eq!((s.branch.ahead, s.branch.behind), (2, 3));
    }

    #[test]
    fn unborn_and_detached() {
        let s = parse(b"# branch.oid (initial)\0# branch.head (detached)\0").unwrap();
        assert_eq!(s.branch.oid, None);
        assert_eq!(s.branch.head, None);
    }

    #[test]
    fn parses_every_entry_kind_with_awkward_paths() {
        let input = format!(
            "1 M. N... 100644 100644 100644 {H} {H} src/has space.rs\0\
             1 .M N... 100644 100644 100644 {H} {H} -leading-dash\0\
             2 R. N... 100644 100644 100644 {H} {H} R100 new näme.txt\0old name.txt\0\
             u UU N... 100644 100644 100644 100644 {H} {H} {H} conflict.txt\0\
             ? untracked dir/file\0\
             ! ignored.log\0"
        );
        let s = parse(input.as_bytes()).unwrap();
        assert_eq!(s.files.len(), 6);
        assert_eq!(s.files[0].path, "src/has space.rs");
        assert!(s.files[0].is_staged() && !s.files[0].is_unstaged());
        assert_eq!(s.counts(), (4, 1, 0), "ignored files are not counted");
        assert_eq!(s.files[1].path, "-leading-dash");
        assert!(!s.files[1].is_staged() && s.files[1].is_unstaged());
        assert_eq!(s.files[2].path, "new näme.txt");
        assert_eq!(s.files[2].orig_path.as_deref(), Some("old name.txt"));
        assert_eq!(
            s.files[3].state,
            FileState::Conflicted { code: "UU".into() }
        );
        assert_eq!(s.files[4].path, "untracked dir/file");
        assert_eq!(s.files[4].state, FileState::Untracked);
        assert_eq!(s.files[5].state, FileState::Ignored);
        assert_eq!(s.staged().count(), 2);
        assert_eq!(s.unstaged().count(), 3);
    }

    #[test]
    fn rejects_garbage() {
        assert!(parse(b"x nonsense\0").is_err());
        assert!(parse(b"1 M. too few\0").is_err());
    }

    #[test]
    fn reads_submodule_dirt() {
        let out = b"1 .M SC.. 160000 160000 160000 aaaa aaaa clean moved\x001 .M S.M. 160000 160000 160000 aaaa aaaa my sub\x001 .M S..U 160000 160000 160000 aaaa aaaa other\0";
        let st = parse(out).unwrap();
        assert_eq!(st.dirty_submodules, ["my sub", "other"]);
        assert!(!sub_is_dirty("N..."));
    }
}
