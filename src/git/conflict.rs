//! Files in conflict: the unmerged stages (`git ls-files -u -z`), the conflict markers in a
//! working file, and the writes that resolve them. The marker parser works on bytes, so a file's
//! encoding and line endings survive: only the conflicts the user resolves change, every other
//! byte is written back as it was read.

use std::ops::Range;

use super::repo::Repo;
use super::{GitError, Mode};

/// One stage of an unmerged path: its mode and blob (or commit, for a submodule).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StageEntry {
    pub mode: String,
    pub oid: String,
}

/// An unmerged path and the stages git recorded for it: 1 the common base, 2 ours, 3 theirs.
/// A missing side was deleted (or never added) on that side.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unmerged {
    pub path: String,
    pub base: Option<StageEntry>,
    pub ours: Option<StageEntry>,
    pub theirs: Option<StageEntry>,
}

/// The arguments that produce what [`parse_unmerged`] reads.
pub const LS_FILES_ARGS: &[&str] = &["-c", "core.quotepath=false", "ls-files", "-u", "-z"];

fn bad(detail: &str) -> GitError {
    GitError::Parse {
        what: "ls-files -u",
        detail: detail.into(),
    }
}

/// Reads `git ls-files -u -z`: records `<mode> SP <oid> SP <stage> TAB <path> NUL`, a path's
/// stages next to each other. Pure.
pub fn parse_unmerged(bytes: &[u8]) -> Result<Vec<Unmerged>, GitError> {
    let mut out: Vec<Unmerged> = Vec::new();
    for rec in bytes.split(|&b| b == 0).filter(|r| !r.is_empty()) {
        let rec = std::str::from_utf8(rec).map_err(|_| bad("non-UTF-8 record"))?;
        let (meta, path) = rec.split_once('\t').ok_or_else(|| bad("no tab"))?;
        let mut parts = meta.split(' ');
        let (Some(mode), Some(oid), Some(stage), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(bad(rec));
        };
        let entry = StageEntry {
            mode: mode.into(),
            oid: oid.into(),
        };
        if out.last().is_none_or(|u| u.path != path) {
            out.push(Unmerged {
                path: path.into(),
                ..Default::default()
            });
        }
        let u = out.last_mut().expect("just pushed");
        match stage {
            "1" => u.base = Some(entry),
            "2" => u.ours = Some(entry),
            "3" => u.theirs = Some(entry),
            _ => return Err(bad(rec)),
        }
    }
    Ok(out)
}

/// What kind of conflict a path is in, which decides the choices the user is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictKind {
    /// Both sides changed the text: resolve hunk by hunk.
    Text,
    /// Binary content or a symbolic link: pick one side whole.
    Binary,
    /// We deleted it, they changed it: keep their version or delete it.
    DeletedByUs,
    /// They deleted it, we changed it: keep ours or delete it.
    DeletedByThem,
    /// Only we have it (often a rename the other side changed): keep or delete.
    AddedByUs,
    /// Only they have it (often a rename on their side): keep or delete.
    AddedByThem,
    /// Both deleted it (a file renamed differently on each side): delete it.
    BothDeleted,
    /// A submodule pointing at different commits: pick one.
    Submodule,
}

const SUBMODULE_MODE: &str = "160000";
const SYMLINK_MODE: &str = "120000";

/// The kind of conflict, from the stages and whether either side's content is binary. Pure.
pub fn classify(u: &Unmerged, binary: bool) -> ConflictKind {
    let stages = [&u.base, &u.ours, &u.theirs];
    let any_mode = |m: &str| {
        stages
            .iter()
            .any(|s| s.as_ref().is_some_and(|e| e.mode == m))
    };
    if any_mode(SUBMODULE_MODE) {
        return ConflictKind::Submodule;
    }
    match (&u.ours, &u.theirs) {
        (None, None) => ConflictKind::BothDeleted,
        (None, Some(_)) if u.base.is_some() => ConflictKind::DeletedByUs,
        (None, Some(_)) => ConflictKind::AddedByThem,
        (Some(_), None) if u.base.is_some() => ConflictKind::DeletedByThem,
        (Some(_), None) => ConflictKind::AddedByUs,
        (Some(_), Some(_)) if binary || any_mode(SYMLINK_MODE) => ConflictKind::Binary,
        (Some(_), Some(_)) => ConflictKind::Text,
    }
}

/// Git's own test for binary content: a NUL byte in the first 8000 bytes.
pub fn looks_binary(bytes: &[u8]) -> bool {
    bytes.iter().take(8000).any(|&b| b == 0)
}

/// The default length of a conflict marker (`<<<<<<<`).
pub const DEFAULT_MARKER_SIZE: usize = 7;

/// Reads `git check-attr -z conflict-marker-size -- <path>` (`path NUL attr NUL value NUL`):
/// the marker length set in `.gitattributes`, else the default. Pure.
pub fn parse_marker_size(bytes: &[u8]) -> usize {
    bytes
        .split(|&b| b == 0)
        .nth(2)
        .and_then(|v| std::str::from_utf8(v).ok())
        .and_then(|v| v.trim().parse().ok())
        .filter(|&n: &usize| n > 0)
        .unwrap_or(DEFAULT_MARKER_SIZE)
}

/// One conflict between markers. Each side's bytes keep their own line endings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hunk {
    /// The text after `<<<<<<<` (git writes `HEAD` or the branch name).
    pub ours_label: String,
    pub ours: Vec<u8>,
    /// The common base, when `merge.conflictStyle` is `diff3` or `zdiff3`.
    pub base: Option<Vec<u8>>,
    /// The text after `>>>>>>>` (the incoming branch or commit).
    pub theirs_label: String,
    pub theirs: Vec<u8>,
    /// The hunk exactly as read, markers included.
    pub raw: Vec<u8>,
    /// The line ending of the marker lines, used when two sides are joined.
    pub eol: &'static [u8],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Segment {
    Text(Vec<u8>),
    Conflict(Hunk),
}

/// How one conflict is resolved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    Ours,
    Theirs,
    /// Ours, then theirs below it.
    OursThenTheirs,
    /// Theirs, then ours below it.
    TheirsThenOurs,
}

/// Which text a line count is taken over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// The file as it is, markers included.
    Merged,
    /// Every conflict taken from ours.
    Ours,
    /// Every conflict taken from theirs.
    Theirs,
}

/// A part of a conflict, for colouring the rows of the result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Marker,
    Ours,
    Base,
    Theirs,
}

/// A working file split into plain text and conflicts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doc {
    pub segments: Vec<Segment>,
}

/// Splits after each `\n`, keeping it.
fn lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    bytes.split_inclusive(|&b| b == b'\n')
}

fn line_count(bytes: &[u8]) -> usize {
    lines(bytes).count()
}

/// The label of a marker line made of exactly `size` copies of `ch`, then the end of the line or
/// a space and a label; `None` when the line is not that marker.
fn marker(line: &[u8], ch: u8, size: usize) -> Option<String> {
    if line.len() < size || !line[..size].iter().all(|&b| b == ch) {
        return None;
    }
    let rest = &line[size..];
    let rest = rest.strip_suffix(b"\n").unwrap_or(rest);
    let rest = rest.strip_suffix(b"\r").unwrap_or(rest);
    if rest.is_empty() {
        return Some(String::new());
    }
    let label = rest.strip_prefix(b" ")?;
    Some(String::from_utf8_lossy(label).into_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Ours,
    Base,
    Theirs,
}

/// Parses the conflict markers of `size` in `text`. A marker of another length is text (git
/// lengthens markers for a file whose content looks like one), and a conflict with no closing
/// marker is left as text. Pure; `render` gives back exactly `text`.
pub fn parse_markers(text: &[u8], size: usize) -> Doc {
    let mut doc = Doc::default();
    let mut plain: Vec<u8> = Vec::new();
    let mut open: Option<(Hunk, Part)> = None;
    for line in lines(text) {
        match open.as_mut() {
            None => match marker(line, b'<', size) {
                Some(label) => {
                    if !plain.is_empty() {
                        doc.segments.push(Segment::Text(std::mem::take(&mut plain)));
                    }
                    let eol: &'static [u8] = if line.ends_with(b"\r\n") {
                        b"\r\n"
                    } else {
                        b"\n"
                    };
                    let hunk = Hunk {
                        ours_label: label,
                        ours: Vec::new(),
                        base: None,
                        theirs_label: String::new(),
                        theirs: Vec::new(),
                        raw: line.to_vec(),
                        eol,
                    };
                    open = Some((hunk, Part::Ours));
                }
                None => plain.extend_from_slice(line),
            },
            Some((hunk, part)) => {
                hunk.raw.extend_from_slice(line);
                match *part {
                    Part::Ours if marker(line, b'|', size).is_some() => {
                        hunk.base = Some(Vec::new());
                        *part = Part::Base;
                    }
                    Part::Ours | Part::Base if marker(line, b'=', size).is_some() => {
                        *part = Part::Theirs
                    }
                    Part::Theirs => {
                        if let Some(label) = marker(line, b'>', size) {
                            let (mut hunk, _) = open.take().expect("open");
                            hunk.theirs_label = label;
                            doc.segments.push(Segment::Conflict(hunk));
                        } else {
                            hunk.theirs.extend_from_slice(line);
                        }
                    }
                    Part::Ours => hunk.ours.extend_from_slice(line),
                    Part::Base => hunk.base.get_or_insert_default().extend_from_slice(line),
                }
            }
        }
    }
    if let Some((hunk, _)) = open {
        plain.extend_from_slice(&hunk.raw);
    }
    if !plain.is_empty() {
        doc.segments.push(Segment::Text(plain));
    }
    doc
}

/// `a` then `b`, with a line break between them if `a` does not end in one.
fn join(a: &[u8], b: &[u8], eol: &[u8]) -> Vec<u8> {
    let mut out = a.to_vec();
    if !a.is_empty() && !b.is_empty() && !a.ends_with(b"\n") {
        out.extend_from_slice(eol);
    }
    out.extend_from_slice(b);
    out
}

impl Hunk {
    pub fn resolved(&self, choice: Choice) -> Vec<u8> {
        match choice {
            Choice::Ours => self.ours.clone(),
            Choice::Theirs => self.theirs.clone(),
            Choice::OursThenTheirs => join(&self.ours, &self.theirs, self.eol),
            Choice::TheirsThenOurs => join(&self.theirs, &self.ours, self.eol),
        }
    }
}

impl Doc {
    pub fn parse(text: &[u8], size: usize) -> Self {
        parse_markers(text, size)
    }

    /// How many conflicts are left.
    pub fn conflicts(&self) -> usize {
        self.segments
            .iter()
            .filter(|s| matches!(s, Segment::Conflict(_)))
            .count()
    }

    pub fn hunks(&self) -> impl Iterator<Item = &Hunk> {
        self.segments.iter().filter_map(|s| match s {
            Segment::Conflict(h) => Some(h),
            Segment::Text(_) => None,
        })
    }

    /// The file's bytes: plain text and unresolved conflicts exactly as read.
    pub fn render(&self) -> Vec<u8> {
        self.render_as(View::Merged)
    }

    /// The file with every conflict taken from one side (`View::Merged` keeps the markers).
    pub fn render_as(&self, view: View) -> Vec<u8> {
        let mut out = Vec::new();
        for s in &self.segments {
            match s {
                Segment::Text(t) => out.extend_from_slice(t),
                Segment::Conflict(h) => out.extend_from_slice(match view {
                    View::Merged => &h.raw,
                    View::Ours => &h.ours,
                    View::Theirs => &h.theirs,
                }),
            }
        }
        out
    }

    /// Resolves conflict `ix` (counting conflicts only); other bytes are untouched.
    pub fn resolve(&mut self, ix: usize, choice: Choice) {
        if let Some(seg) = self
            .segments
            .iter_mut()
            .filter(|s| matches!(s, Segment::Conflict(_)))
            .nth(ix)
            && let Segment::Conflict(h) = seg
        {
            *seg = Segment::Text(h.resolved(choice));
        }
    }

    /// Resolves conflict `ix` (counting conflicts only) with text of the user's choosing (an
    /// accepted AI suggestion); other bytes are untouched.
    pub fn resolve_with(&mut self, ix: usize, bytes: Vec<u8>) {
        if let Some(seg) = self
            .segments
            .iter_mut()
            .filter(|s| matches!(s, Segment::Conflict(_)))
            .nth(ix)
        {
            *seg = Segment::Text(bytes);
        }
    }

    /// The 0-based line where each conflict starts in `view` (where it would be in a file with
    /// every conflict taken from that side).
    pub fn starts(&self, view: View) -> Vec<usize> {
        let mut line = 0;
        let mut out = Vec::new();
        for s in &self.segments {
            match s {
                Segment::Text(t) => line += line_count(t),
                Segment::Conflict(h) => {
                    out.push(line);
                    line += line_count(match view {
                        View::Merged => &h.raw,
                        View::Ours => &h.ours,
                        View::Theirs => &h.theirs,
                    });
                }
            }
        }
        out
    }

    /// The rows of each part of every conflict in the merged file, for colouring.
    pub fn regions(&self) -> Vec<(Range<usize>, Region)> {
        let mut out = Vec::new();
        let mut line = 0;
        for s in &self.segments {
            match s {
                Segment::Text(t) => line += line_count(t),
                Segment::Conflict(h) => {
                    let mut push = |n: usize, r: Region| {
                        if n > 0 {
                            out.push((line..line + n, r));
                        }
                        line += n;
                    };
                    push(1, Region::Marker);
                    push(line_count(&h.ours), Region::Ours);
                    if let Some(b) = &h.base {
                        push(1, Region::Marker);
                        push(line_count(b), Region::Base);
                    }
                    push(1, Region::Marker);
                    push(line_count(&h.theirs), Region::Theirs);
                    push(1, Region::Marker);
                }
            }
        }
        out
    }
}

/// The file as editable text: UTF-8 with `\r\n` shown as `\n`. `None` for a file that is not
/// UTF-8, which is then resolved by choices only (never re-encoded).
pub fn to_display(bytes: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.replace("\r\n", "\n"))
}

/// The line ending most of the file's lines use.
pub fn dominant_eol(bytes: &[u8]) -> &'static [u8] {
    let crlf = bytes.windows(2).filter(|w| w == b"\r\n").count();
    let lf = bytes.iter().filter(|&&b| b == b'\n').count() - crlf;
    if crlf > lf { b"\r\n" } else { b"\n" }
}

/// Applies a hand edit to the file's bytes. `new` is the edited display text of `master`
/// ([`to_display`]); the lines before and after the edited block keep their exact bytes, and the
/// edited lines get the file's usual line ending. Pure.
pub fn apply_edit(master: &[u8], new: &str) -> Vec<u8> {
    let old_lines: Vec<&[u8]> = lines(master).collect();
    let shown = |l: &[u8]| -> Vec<u8> {
        match l.strip_suffix(b"\r\n") {
            Some(body) => [body, b"\n"].concat(),
            None => l.to_vec(),
        }
    };
    let old_shown: Vec<Vec<u8>> = old_lines.iter().map(|l| shown(l)).collect();
    let new_lines: Vec<&[u8]> = lines(new.as_bytes()).collect();
    let prefix = old_shown
        .iter()
        .zip(&new_lines)
        .take_while(|(a, b)| a.as_slice() == **b)
        .count();
    let room = old_shown.len().min(new_lines.len()) - prefix;
    let suffix = old_shown
        .iter()
        .rev()
        .zip(new_lines.iter().rev())
        .take(room)
        .take_while(|(a, b)| a.as_slice() == **b)
        .count();
    let eol = dominant_eol(master);
    let mut out = Vec::with_capacity(master.len());
    for l in &old_lines[..prefix] {
        out.extend_from_slice(l);
    }
    for l in &new_lines[prefix..new_lines.len() - suffix] {
        match l.strip_suffix(b"\n") {
            Some(body) => {
                out.extend_from_slice(body);
                out.extend_from_slice(eol);
            }
            None => out.extend_from_slice(l),
        }
    }
    for l in &old_lines[old_lines.len() - suffix..] {
        out.extend_from_slice(l);
    }
    out
}

/// One conflicted path, ready to show.
#[derive(Clone, Debug)]
pub struct Conflict {
    pub unmerged: Unmerged,
    pub kind: ConflictKind,
    /// The working file's bytes (`None` when it is not on disk).
    pub worktree: Option<Vec<u8>>,
    pub marker_size: usize,
}

/// Which side a whole file is taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Ours,
    Theirs,
}

impl Side {
    fn flag(self) -> &'static str {
        match self {
            Side::Ours => "--ours",
            Side::Theirs => "--theirs",
        }
    }
}

impl Repo {
    /// Every path in conflict, in git's order.
    pub async fn unmerged(&self) -> Result<Vec<Unmerged>, GitError> {
        parse_unmerged(&self.git.run_async(LS_FILES_ARGS, Mode::Background).await?)
    }

    /// A stage's content (`git cat-file blob <oid>`).
    pub async fn blob(&self, oid: &str) -> Result<Vec<u8>, GitError> {
        self.git
            .run_async(["cat-file", "blob", oid], Mode::Background)
            .await
    }

    /// Reads one conflicted path: its stages, kind, working bytes and marker size.
    pub async fn conflict(&self, path: &str) -> Result<Conflict, GitError> {
        let unmerged = self
            .unmerged()
            .await?
            .into_iter()
            .find(|u| u.path == path)
            .ok_or_else(|| GitError::Other(format!("{path} is no longer in conflict")))?;
        let is_blob = |e: &Option<StageEntry>| {
            e.as_ref()
                .filter(|e| e.mode != SUBMODULE_MODE)
                .map(|e| e.oid.clone())
        };
        let mut binary = false;
        for oid in [is_blob(&unmerged.ours), is_blob(&unmerged.theirs)]
            .into_iter()
            .flatten()
        {
            binary |= looks_binary(&self.blob(&oid).await?);
        }
        let kind = classify(&unmerged, binary);
        let worktree = std::fs::read(self.root.join(path)).ok();
        let attr = self
            .git
            .run_async(
                ["check-attr", "-z", "conflict-marker-size", "--", path],
                Mode::Background,
            )
            .await?;
        Ok(Conflict {
            unmerged,
            kind,
            worktree,
            marker_size: parse_marker_size(&attr),
        })
    }

    /// Writes the resolved bytes to the working file; with `mark`, stages it (resolved).
    pub async fn save_resolution(
        &self,
        path: &str,
        bytes: &[u8],
        mark: bool,
    ) -> Result<(), GitError> {
        std::fs::write(self.root.join(path), bytes)
            .map_err(|e| GitError::Other(format!("could not write {path}: {e}")))?;
        if mark {
            self.keep_file(path).await?;
        }
        Ok(())
    }

    /// Takes one side's whole file and marks it resolved.
    pub async fn take_side(&self, path: &str, side: Side) -> Result<(), GitError> {
        self.git
            .run_async(["checkout", side.flag(), "--", path], Mode::User)
            .await?;
        self.keep_file(path).await
    }

    /// Marks the path resolved as it is in the working tree (`git add`).
    pub async fn keep_file(&self, path: &str) -> Result<(), GitError> {
        self.git
            .run_async(["add", "--", path], Mode::User)
            .await
            .map(|_| ())
    }

    /// Resolves the conflict by deleting the path (`git rm`).
    pub async fn delete_file(&self, path: &str) -> Result<(), GitError> {
        self.git
            .run_async(["rm", "-q", "--ignore-unmatch", "--", path], Mode::User)
            .await
            .map(|_| ())
    }

    /// Resolves a submodule conflict by recording `commit` for it.
    pub async fn take_submodule(&self, path: &str, commit: &str) -> Result<(), GitError> {
        let info = format!("{SUBMODULE_MODE},{commit},{path}");
        self.git
            .run_async(["update-index", "--cacheinfo", &info], Mode::User)
            .await
            .map(|_| ())
    }

    /// Puts a resolved path back in conflict, markers and all (`git checkout -m`). The working
    /// file's current content is replaced.
    pub async fn reopen_conflict(&self, path: &str) -> Result<(), GitError> {
        self.git
            .run_async(["checkout", "-m", "--", path], Mode::User)
            .await
            .map(|_| ())
    }

    /// The merge tool the user configured (`merge.tool`), if any.
    pub async fn merge_tool(&self) -> Result<Option<String>, GitError> {
        let out = self
            .git
            .run_accepting_with_input_async(
                ["config", "--get", "merge.tool"],
                Mode::Background,
                None,
                &[0, 1],
            )
            .await?;
        let tool = String::from_utf8_lossy(&out).trim().to_string();
        Ok((!tool.is_empty()).then_some(tool))
    }

    /// Opens the user's merge tool on one path and waits for it to close. Git marks the path
    /// resolved when the tool reports success.
    pub async fn run_merge_tool(&self, path: &str, tool: &str) -> Result<(), GitError> {
        let tool = format!("--tool={tool}");
        self.git
            .run_async(["mergetool", &tool, "--no-prompt", "--", path], Mode::User)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::history::InProgress;
    use crate::git::repo::testutil::{git, init, user_repo};
    use std::path::Path;

    // `git ls-files -u -z` captured from a modify/delete and a both-modified conflict.
    const LS_FILES: &[u8] = b"100644 1111111111111111111111111111111111111111 1\tgone.txt\0\
100644 3333333333333333333333333333333333333333 3\tgone.txt\0\
100644 4444444444444444444444444444444444444444 1\tsrc/a b.txt\0\
100644 5555555555555555555555555555555555555555 2\tsrc/a b.txt\0\
100755 6666666666666666666666666666666666666666 3\tsrc/a b.txt\0\
160000 7777777777777777777777777777777777777777 2\tsub\0\
160000 8888888888888888888888888888888888888888 3\tsub\0";

    #[test]
    fn parses_ls_files_unmerged_and_classifies() {
        let u = parse_unmerged(LS_FILES).unwrap();
        assert_eq!(u.len(), 3);
        assert_eq!(u[0].path, "gone.txt");
        assert!(u[0].ours.is_none() && u[0].base.is_some() && u[0].theirs.is_some());
        assert_eq!(classify(&u[0], false), ConflictKind::DeletedByUs);
        assert_eq!(u[1].path, "src/a b.txt");
        assert_eq!(u[1].theirs.as_ref().unwrap().mode, "100755");
        assert_eq!(classify(&u[1], false), ConflictKind::Text);
        assert_eq!(classify(&u[1], true), ConflictKind::Binary);
        assert_eq!(classify(&u[2], false), ConflictKind::Submodule);
        let only = |ours: bool, base: bool| Unmerged {
            path: "x".into(),
            base: base.then(|| u[0].base.clone().unwrap()),
            ours: ours.then(|| u[0].base.clone().unwrap()),
            theirs: (!ours).then(|| u[0].base.clone().unwrap()),
        };
        assert_eq!(
            classify(&only(true, true), false),
            ConflictKind::DeletedByThem
        );
        assert_eq!(classify(&only(true, false), false), ConflictKind::AddedByUs);
        assert_eq!(
            classify(&only(false, false), false),
            ConflictKind::AddedByThem
        );
        let both_gone = Unmerged {
            base: u[0].base.clone(),
            ..Default::default()
        };
        assert_eq!(classify(&both_gone, false), ConflictKind::BothDeleted);
        assert!(parse_unmerged(b"100644 abc\tx\0").is_err());
        assert!(parse_unmerged(b"").unwrap().is_empty());
    }

    #[test]
    fn reads_the_marker_size_attribute() {
        assert_eq!(
            parse_marker_size(b"a.txt\0conflict-marker-size\0unspecified\0"),
            7
        );
        assert_eq!(
            parse_marker_size(b"a.txt\0conflict-marker-size\x0032\0"),
            32
        );
        assert_eq!(parse_marker_size(b""), 7);
    }

    const MERGE: &[u8] = b"top\n<<<<<<< HEAD\nours 1\nours 2\n=======\ntheirs\n>>>>>>> feature\nmid\n<<<<<<< HEAD\nA\n=======\nB\n>>>>>>> feature\nend";

    #[test]
    fn parses_hunks_and_renders_back_exactly() {
        let doc = Doc::parse(MERGE, 7);
        assert_eq!(doc.conflicts(), 2);
        assert_eq!(doc.render(), MERGE);
        let h = doc.hunks().next().unwrap();
        assert_eq!(h.ours_label, "HEAD");
        assert_eq!(h.theirs_label, "feature");
        assert_eq!(h.ours, b"ours 1\nours 2\n");
        assert_eq!(h.theirs, b"theirs\n");
        assert!(h.base.is_none());
        assert_eq!(doc.starts(View::Merged), vec![1, 8]);
        assert_eq!(doc.starts(View::Ours), vec![1, 4]);
        assert_eq!(doc.starts(View::Theirs), vec![1, 3]);
        assert_eq!(doc.regions()[0], (1..2, Region::Marker));
        assert_eq!(doc.regions()[1], (2..4, Region::Ours));
    }

    #[test]
    fn takes_ours_theirs_and_both_with_exact_bytes() {
        let take = |ix: usize, c: Choice| {
            let mut d = Doc::parse(MERGE, 7);
            d.resolve(ix, c);
            d.render()
        };
        let rest = b"mid\n<<<<<<< HEAD\nA\n=======\nB\n>>>>>>> feature\nend";
        assert_eq!(
            take(0, Choice::Ours),
            [&b"top\nours 1\nours 2\n"[..], rest].concat()
        );
        assert_eq!(
            take(0, Choice::Theirs),
            [&b"top\ntheirs\n"[..], rest].concat()
        );
        assert_eq!(
            take(0, Choice::OursThenTheirs),
            [&b"top\nours 1\nours 2\ntheirs\n"[..], rest].concat()
        );
        assert_eq!(
            take(0, Choice::TheirsThenOurs),
            [&b"top\ntheirs\nours 1\nours 2\n"[..], rest].concat()
        );
        let mut d = Doc::parse(MERGE, 7);
        d.resolve(1, Choice::Theirs);
        d.resolve(0, Choice::Ours);
        assert_eq!(d.conflicts(), 0);
        assert_eq!(d.render(), b"top\nours 1\nours 2\nmid\nB\nend");
        let mut d = Doc::parse(MERGE, 7);
        d.resolve(0, Choice::Ours);
        d.resolve(0, Choice::Ours);
        assert_eq!(d.render(), Doc::parse(MERGE, 7).render_as(View::Ours));
    }

    #[test]
    fn reads_diff3_and_zdiff3_bases() {
        let text = b"<<<<<<< HEAD\nx\n||||||| base\nold\n=======\ny\n>>>>>>> other\n";
        let doc = Doc::parse(text, 7);
        let h = doc.hunks().next().unwrap();
        assert_eq!(h.base.as_deref(), Some(&b"old\n"[..]));
        assert_eq!(
            (h.ours.as_slice(), h.theirs.as_slice()),
            (&b"x\n"[..], &b"y\n"[..])
        );
        assert_eq!(doc.render(), text);
        assert!(doc.regions().iter().any(|r| r.1 == Region::Base));
        // An empty base (zdiff3 with both sides adding).
        let z = b"<<<<<<< HEAD\nx\n||||||| merged common ancestors\n=======\ny\n>>>>>>> other\n";
        let doc = Doc::parse(z, 7);
        assert_eq!(doc.hunks().next().unwrap().base.as_deref(), Some(&b""[..]));
    }

    #[test]
    fn text_that_only_looks_like_markers_is_kept() {
        // Longer markers, a marker inside a side, a separator outside a conflict, and an
        // unterminated conflict are all plain text.
        let text = b"<<<<<<<< not a marker\n=======\n<<<<<<< HEAD\n<<<<<<< inner\n=======\nb\n>>>>>>> x\n<<<<<<< open\nnever closed\n";
        let doc = Doc::parse(text, 7);
        assert_eq!(doc.conflicts(), 1);
        assert_eq!(doc.hunks().next().unwrap().ours, b"<<<<<<< inner\n");
        assert_eq!(doc.render(), text);
        // With a longer marker size, the 7-character markers are text.
        let long = b"<<<<<<<<<< HEAD\n=======\na\n==========\nb\n>>>>>>>>>> x\n";
        let doc = Doc::parse(long, 10);
        assert_eq!(doc.hunks().next().unwrap().ours, b"=======\na\n");
    }

    #[test]
    fn keeps_crlf_and_joins_with_the_files_line_ending() {
        let text = b"a\r\n<<<<<<< HEAD\r\nx\r\n=======\r\ny\r\n>>>>>>> t\r\nz\r\n";
        let mut d = Doc::parse(text, 7);
        assert_eq!(d.render(), text);
        d.resolve(0, Choice::OursThenTheirs);
        assert_eq!(d.render(), b"a\r\nx\r\ny\r\nz\r\n");
        // A side without a final line break still gets one before the other side.
        let no_eol = b"<<<<<<< HEAD\r\nx=======\r\ny\r\n>>>>>>> t\r\n";
        let h = Doc::parse(no_eol, 7);
        assert_eq!(h.conflicts(), 0, "the separator must start a line");
        let h = Hunk {
            ours_label: String::new(),
            ours: b"x".to_vec(),
            base: None,
            theirs_label: String::new(),
            theirs: b"y\r\n".to_vec(),
            raw: Vec::new(),
            eol: b"\r\n",
        };
        assert_eq!(h.resolved(Choice::OursThenTheirs), b"x\r\ny\r\n");
    }

    #[test]
    fn a_hand_edit_rewrites_only_the_edited_lines() {
        // Mixed endings: the untouched lines keep theirs, the edited line gets the usual one.
        let master = b"one\r\ntwo\r\nthree\nfour\r\n";
        let shown = to_display(master).unwrap();
        assert_eq!(shown, "one\ntwo\nthree\nfour\n");
        assert_eq!(apply_edit(master, &shown), master);
        let edited = shown.replace("two", "TWO");
        assert_eq!(
            apply_edit(master, &edited),
            b"one\r\nTWO\r\nthree\nfour\r\n"
        );
        let added = shown.replace("four\n", "four\nfive");
        assert_eq!(
            apply_edit(master, &added),
            b"one\r\ntwo\r\nthree\nfour\r\nfive"
        );
        assert_eq!(apply_edit(master, "one\nfour\n"), b"one\r\nfour\r\n");
        assert_eq!(apply_edit(b"", "x\n"), b"x\n");
        assert!(to_display(b"\xff\xfe").is_none());
    }

    // In temp repos

    fn repo_with(dir: &Path, base: &[u8], ours: &[u8], theirs: &[u8]) -> Repo {
        init(dir);
        git(dir, &["config", "core.autocrlf", "false"]);
        let r = user_repo(dir);
        std::fs::write(dir.join("f.txt"), base).unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", "base"]);
        git(dir, &["switch", "-qc", "feature"]);
        std::fs::write(dir.join("f.txt"), theirs).unwrap();
        git(dir, &["commit", "-qam", "theirs"]);
        git(dir, &["switch", "-q", "main"]);
        std::fs::write(dir.join("f.txt"), ours).unwrap();
        git(dir, &["commit", "-qam", "ours"]);
        r
    }

    fn merge(dir: &Path, extra: &[&str]) {
        let mut args = vec!["-c", "core.autocrlf=false"];
        args.extend_from_slice(extra);
        args.extend_from_slice(&["merge", "-q", "feature"]);
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=T", "-c", "user.email=t@e"])
            .args(&args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                dir.parent().unwrap().join("empty-gitconfig"),
            )
            .output()
            .unwrap();
        assert!(!out.status.success(), "the merge should conflict");
    }

    #[test]
    fn resolves_a_crlf_merge_by_hunk_and_continues() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = &tmp.path().join("a repo");
        std::fs::create_dir(dir).unwrap();
        let r = repo_with(
            dir,
            b"keep\r\nline\r\nkeep too\r\n",
            b"keep\r\nours\r\nkeep too\r\n",
            b"keep\r\ntheirs\r\nkeep too\r\n",
        );
        merge(dir, &["-c", "merge.conflictStyle=diff3"]);
        assert_eq!(r.in_progress().wait().unwrap(), Some(InProgress::Merge));
        let c = r.conflict("f.txt").wait().unwrap();
        assert_eq!(c.kind, ConflictKind::Text);
        let bytes = c.worktree.unwrap();
        let mut doc = Doc::parse(&bytes, c.marker_size);
        assert_eq!(doc.conflicts(), 1);
        assert_eq!(
            doc.hunks().next().unwrap().base.as_deref(),
            Some(&b"line\r\n"[..])
        );
        doc.resolve(0, Choice::TheirsThenOurs);
        r.save_resolution("f.txt", &doc.render(), true)
            .wait()
            .unwrap();
        assert_eq!(
            std::fs::read(dir.join("f.txt")).unwrap(),
            b"keep\r\ntheirs\r\nours\r\nkeep too\r\n"
        );
        assert!(r.unmerged().wait().unwrap().is_empty());
        r.continue_op(InProgress::Merge).wait().unwrap();
        assert_eq!(r.in_progress().wait().unwrap(), None);
        assert_eq!(
            git(dir, &["log", "-1", "--format=%P"]).split(' ').count(),
            2
        );
    }

    #[test]
    fn reopening_a_resolution_restores_the_markers() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let r = repo_with(dir, b"a\n", b"ours\n", b"theirs\n");
        merge(dir, &[]);
        r.take_side("f.txt", Side::Ours).wait().unwrap();
        assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"ours\n");
        assert!(r.unmerged().wait().unwrap().is_empty());
        r.reopen_conflict("f.txt").wait().unwrap();
        assert_eq!(r.unmerged().wait().unwrap().len(), 1);
        // git labels the restored markers "ours" and "theirs" rather than the branch names.
        let doc = Doc::parse(&std::fs::read(dir.join("f.txt")).unwrap(), 7);
        let h = doc.hunks().next().expect("markers are back");
        assert_eq!(
            (h.ours.as_slice(), h.theirs.as_slice()),
            (&b"ours\n"[..], &b"theirs\n"[..])
        );
        r.take_side("f.txt", Side::Theirs).wait().unwrap();
        assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"theirs\n");
    }

    #[test]
    fn modify_delete_in_both_directions() {
        for (we_delete, keep) in [(true, true), (true, false), (false, true), (false, false)] {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path();
            init(dir);
            let r = user_repo(dir);
            std::fs::write(dir.join("f.txt"), "a\n").unwrap();
            git(dir, &["add", "."]);
            git(dir, &["commit", "-qm", "base"]);
            git(dir, &["switch", "-qc", "feature"]);
            let change = |dir: &Path, delete: bool| {
                if delete {
                    git(dir, &["rm", "-q", "f.txt"]);
                    git(dir, &["commit", "-qm", "delete"]);
                } else {
                    std::fs::write(dir.join("f.txt"), "changed\n").unwrap();
                    git(dir, &["commit", "-qam", "change"]);
                }
            };
            change(dir, !we_delete);
            git(dir, &["switch", "-q", "main"]);
            change(dir, we_delete);
            merge(dir, &[]);
            let c = r.conflict("f.txt").wait().unwrap();
            let want = if we_delete {
                ConflictKind::DeletedByUs
            } else {
                ConflictKind::DeletedByThem
            };
            assert_eq!(c.kind, want);
            if keep {
                r.keep_file("f.txt").wait().unwrap();
                assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"changed\n");
            } else {
                r.delete_file("f.txt").wait().unwrap();
                assert!(!dir.join("f.txt").exists());
            }
            assert!(r.unmerged().wait().unwrap().is_empty());
            r.continue_op(InProgress::Merge).wait().unwrap();
        }
    }

    #[test]
    fn binary_conflict_takes_a_side() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let r = repo_with(dir, b"\0base", b"\0ours", b"\0theirs");
        merge(dir, &[]);
        let c = r.conflict("f.txt").wait().unwrap();
        assert_eq!(c.kind, ConflictKind::Binary);
        r.take_side("f.txt", Side::Theirs).wait().unwrap();
        assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"\0theirs");
        r.continue_op(InProgress::Merge).wait().unwrap();
    }

    #[test]
    fn rename_rename_is_two_one_sided_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let r = user_repo(dir);
        std::fs::write(dir.join("old.txt"), "content\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", "base"]);
        git(dir, &["switch", "-qc", "feature"]);
        git(dir, &["mv", "old.txt", "theirs.txt"]);
        git(dir, &["commit", "-qm", "rename theirs"]);
        git(dir, &["switch", "-q", "main"]);
        git(dir, &["mv", "old.txt", "ours.txt"]);
        git(dir, &["commit", "-qm", "rename ours"]);
        merge(dir, &[]);
        let kinds: Vec<(String, ConflictKind)> = r
            .unmerged()
            .wait()
            .unwrap()
            .iter()
            .map(|u| (u.path.clone(), classify(u, false)))
            .collect();
        assert!(
            kinds.contains(&("old.txt".into(), ConflictKind::BothDeleted)),
            "{kinds:?}"
        );
        assert!(kinds.contains(&("ours.txt".into(), ConflictKind::AddedByUs)));
        assert!(kinds.contains(&("theirs.txt".into(), ConflictKind::AddedByThem)));
        r.delete_file("old.txt").wait().unwrap();
        r.keep_file("ours.txt").wait().unwrap();
        r.delete_file("theirs.txt").wait().unwrap();
        assert!(r.unmerged().wait().unwrap().is_empty());
        r.continue_op(InProgress::Merge).wait().unwrap();
        assert!(dir.join("ours.txt").exists() && !dir.join("theirs.txt").exists());
    }

    #[test]
    fn submodule_conflict_takes_a_commit() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let r = user_repo(dir);
        std::fs::write(dir.join("x"), "x\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", "base"]);
        let gitlink = |sha: &str| {
            git(
                dir,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("160000,{sha},sub"),
                ],
            );
        };
        // Fake gitlink ids of the suite's object format (40 or 64 digits).
        let n = crate::git::repo::testutil::test_format().hex_len();
        let (a, b, c) = ("1".repeat(n), "2".repeat(n), "3".repeat(n));
        let (a, b, c) = (a.as_str(), b.as_str(), c.as_str());
        gitlink(a);
        git(dir, &["commit", "-qm", "sub a"]);
        git(dir, &["switch", "-qc", "feature"]);
        gitlink(b);
        git(dir, &["commit", "-qm", "sub b"]);
        git(dir, &["switch", "-q", "main"]);
        gitlink(c);
        git(dir, &["commit", "-qm", "sub c"]);
        merge(dir, &[]);
        let c2 = r.conflict("sub").wait().unwrap();
        assert_eq!(c2.kind, ConflictKind::Submodule);
        assert_eq!(c2.unmerged.theirs.as_ref().unwrap().oid, b);
        r.take_submodule("sub", b).wait().unwrap();
        assert!(r.unmerged().wait().unwrap().is_empty());
        assert_eq!(
            git(dir, &["ls-files", "-s", "sub"]).split(' ').nth(1),
            Some(b)
        );
    }

    #[test]
    fn resolves_a_rebase_conflict_and_continues() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let r = repo_with(dir, b"a\n", b"ours\n", b"theirs\n");
        git(dir, &["switch", "-q", "feature"]);
        let err = r.rebase_onto("main");
        assert!(err.wait().is_err());
        assert_eq!(r.in_progress().wait().unwrap(), Some(InProgress::Rebase));
        let c = r.conflict("f.txt").wait().unwrap();
        let mut doc = Doc::parse(c.worktree.as_ref().unwrap(), c.marker_size);
        doc.resolve(0, Choice::OursThenTheirs);
        r.save_resolution("f.txt", &doc.render(), true)
            .wait()
            .unwrap();
        r.continue_op(InProgress::Rebase).wait().unwrap();
        assert_eq!(r.in_progress().wait().unwrap(), None);
        assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"ours\ntheirs\n");
        assert_eq!(git(dir, &["log", "-1", "--format=%s"]).trim(), "theirs");
    }

    #[test]
    fn finds_no_merge_tool_unless_configured() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let r = user_repo(dir);
        assert_eq!(r.merge_tool().wait().unwrap(), None);
        git(dir, &["config", "merge.tool", "mytool"]);
        assert_eq!(r.merge_tool().wait().unwrap().as_deref(), Some("mytool"));
    }
}
