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
mod tests;
