//! Blame: which commit last changed each line of a file, from `git blame --porcelain`.

use super::repo::Repo;
use super::{GitError, Mode};

/// The ignore list git's own tooling and GitHub read by convention.
pub const IGNORE_REVS_FILE: &str = ".git-blame-ignore-revs";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BlameCommit {
    pub id: String,
    pub author: String,
    /// Without the angle brackets.
    pub author_mail: String,
    pub author_time: i64,
    pub summary: String,
    /// The line comes from the oldest commit blame looked at (a root, or the edge of a range):
    /// it may be older still.
    pub boundary: bool,
    /// The file's name in this commit (it differs from today's after a rename).
    pub filename: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlameLine {
    /// Index into [`Blame::commits`].
    pub commit: usize,
    /// The line's number in that commit's version of the file, and in the blamed version (from 1).
    pub orig_line: u32,
    pub line: u32,
    /// The line's text, without its line ending (a trailing `\r` of a CRLF file is dropped).
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Blame {
    pub commits: Vec<BlameCommit>,
    pub lines: Vec<BlameLine>,
}

/// `git blame` arguments: of `rev` (the working tree when `None`), whitespace changes ignored
/// on request, and an ignore-revs file when given.
pub fn args(
    rev: Option<&str>,
    path: &str,
    ignore_whitespace: bool,
    ignore_revs_file: Option<&str>,
) -> Vec<String> {
    let mut a: Vec<String> = vec!["blame".into(), "--porcelain".into()];
    if ignore_whitespace {
        a.push("-w".into());
    }
    if let Some(f) = ignore_revs_file {
        a.push(format!("--ignore-revs-file={f}"));
    }
    a.extend(rev.map(str::to_string));
    a.push("--".into());
    a.push(path.to_string());
    a
}

fn bad(detail: &str) -> GitError {
    GitError::Parse {
        what: "blame",
        detail: detail.chars().take(200).collect(),
    }
}

/// Parses `--porcelain` (and `--line-porcelain`, which repeats each commit's details): a header
/// `<id> <orig> <final> [<count>]`, the commit's details the first time it appears, then the line
/// itself after a tab.
pub fn parse(bytes: &[u8]) -> Result<Blame, GitError> {
    let mut out = Blame::default();
    let mut index = std::collections::HashMap::<String, usize>::new();
    let mut current: Option<(usize, u32, u32)> = None;
    for raw in bytes.split(|&b| b == b'\n') {
        if let Some(text) = raw.strip_prefix(b"\t") {
            let (commit, orig_line, line) =
                current.take().ok_or_else(|| bad("line before header"))?;
            let text = text.strip_suffix(b"\r").unwrap_or(text);
            out.lines.push(BlameLine {
                commit,
                orig_line,
                line,
                text: String::from_utf8_lossy(text).into_owned(),
            });
            continue;
        }
        if raw.is_empty() {
            continue;
        }
        let line = String::from_utf8_lossy(raw);
        if current.is_none() {
            let mut f = line.split(' ');
            let id = f.next().unwrap_or_default();
            if !super::oid::is_full_id(id) {
                return Err(bad(&line));
            }
            let num = |s: Option<&str>| s.and_then(|s| s.parse::<u32>().ok());
            let (Some(orig), Some(fin)) = (num(f.next()), num(f.next())) else {
                return Err(bad(&line));
            };
            let ix = *index.entry(id.to_string()).or_insert_with(|| {
                out.commits.push(BlameCommit {
                    id: id.to_string(),
                    ..Default::default()
                });
                out.commits.len() - 1
            });
            current = Some((ix, orig, fin));
            continue;
        }
        let c = &mut out.commits[current.expect("checked above").0];
        let (key, value) = line.split_once(' ').unwrap_or((&line, ""));
        match key {
            "author" => c.author = value.to_string(),
            "author-mail" => {
                c.author_mail = value
                    .trim_start_matches('<')
                    .trim_end_matches('>')
                    .to_string()
            }
            "author-time" => c.author_time = value.parse().map_err(|_| bad(&line))?,
            "summary" => c.summary = value.to_string(),
            "boundary" => c.boundary = true,
            "filename" => c.filename = value.to_string(),
            _ => {}
        }
    }
    if current.is_some() {
        return Err(bad("header without a line"));
    }
    Ok(out)
}

impl Repo {
    /// Blames `path` at `rev` (the working tree when `None`). The repo's
    /// `.git-blame-ignore-revs` is used when present and `blame.ignoreRevsFile` is not set (git
    /// reads that setting itself).
    pub async fn blame(
        &self,
        rev: Option<&str>,
        path: &str,
        ignore_whitespace: bool,
    ) -> Result<Blame, GitError> {
        let configured = self
            .git
            .run_accepting_with_input_async(
                ["config", "--get", "blame.ignoreRevsFile"],
                Mode::Background,
                None,
                &[0, 1],
            )
            .await
            .map(|o| !o.trim_ascii().is_empty())
            .unwrap_or(false);
        let file =
            (!configured && self.root.join(IGNORE_REVS_FILE).is_file()).then_some(IGNORE_REVS_FILE);
        parse(
            &self
                .git
                .run_async(args(rev, path, ignore_whitespace, file), Mode::Background)
                .await?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn h(c: char) -> String {
        c.to_string().repeat(40)
    }

    #[test]
    fn parses_porcelain_with_repeats_boundary_and_crlf() {
        let a = h('a');
        let b = h('b');
        let text = format!(
            "{a} 1 1 2\nauthor Ann\nauthor-mail <ann@x>\nauthor-time 1700000000\nauthor-tz +0000\n\
             summary first\nboundary\nfilename old name.txt\n\tone\r\n\
             {a} 2 2\n\ttwo\r\n\
             {b} 1 3 1\nauthor Bo\nauthor-mail <bo@x>\nauthor-time 1800000000\nsummary second\n\
             previous {a} old name.txt\nfilename new name.txt\n\t\ttabbed\n"
        );
        let bl = parse(text.as_bytes()).unwrap();
        assert_eq!(bl.commits.len(), 2);
        assert!(bl.commits[0].boundary);
        assert_eq!(bl.commits[0].author_mail, "ann@x");
        assert_eq!(bl.commits[0].filename, "old name.txt");
        assert_eq!(bl.commits[1].filename, "new name.txt");
        assert!(!bl.commits[1].boundary);
        assert_eq!(bl.lines.len(), 3);
        assert_eq!(bl.lines[0].text, "one");
        assert_eq!(bl.lines[1].commit, 0);
        assert_eq!(bl.lines[1].line, 2);
        assert_eq!(bl.lines[2].text, "\ttabbed");
        assert_eq!(bl.lines[2].orig_line, 1);
    }

    #[test]
    fn rejects_broken_output() {
        assert!(parse(b"nonsense 1 1\n\tx\n").is_err());
        assert!(parse(format!("{} 1 1 1\nauthor A\n", h('c')).as_bytes()).is_err());
        assert!(parse(b"").unwrap().lines.is_empty());
    }

    #[test]
    fn args_shape() {
        assert_eq!(
            args(Some("abc"), "a b.txt", true, Some(IGNORE_REVS_FILE)),
            [
                "blame",
                "--porcelain",
                "-w",
                "--ignore-revs-file=.git-blame-ignore-revs",
                "abc",
                "--",
                "a b.txt"
            ]
        );
        assert_eq!(
            args(None, "x", false, None),
            ["blame", "--porcelain", "--", "x"]
        );
    }

    #[test]
    fn blames_a_renamed_file_and_respects_ignore_revs() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        std::fs::write(dir.join("old name.txt"), "alpha\r\nbeta\r\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "first"]);
        let first = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        git(dir, &["mv", "old name.txt", "new name.txt"]);
        git(dir, &["commit", "-q", "-m", "rename"]);
        // Whitespace only.
        std::fs::write(dir.join("new name.txt"), "alpha  \r\nbeta\r\n").unwrap();
        git(dir, &["commit", "-q", "-am", "spaces"]);
        let spaces = git(dir, &["rev-parse", "HEAD"]).trim().to_string();

        let bl = repo
            .blame(Some("HEAD"), "new name.txt", false)
            .wait()
            .unwrap();
        assert_eq!(bl.lines.len(), 2);
        assert_eq!(bl.commits[bl.lines[0].commit].id, spaces);
        let second = &bl.commits[bl.lines[1].commit];
        assert_eq!(second.id, first);
        assert_eq!(second.filename, "old name.txt", "followed the rename");
        assert_eq!(bl.lines[1].text, "beta", "CRLF ending dropped");

        let ws = repo
            .blame(Some("HEAD"), "new name.txt", true)
            .wait()
            .unwrap();
        assert_eq!(ws.commits[ws.lines[0].commit].id, first);

        std::fs::write(dir.join(IGNORE_REVS_FILE), format!("{spaces}\n")).unwrap();
        let ig = repo.blame(None, "new name.txt", false).wait().unwrap();
        assert_eq!(
            ig.commits[ig.lines[0].commit].id, first,
            "ignored revision skipped"
        );
    }
}
