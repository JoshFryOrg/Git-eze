//! The uncommitted work made into several commits: read as numbered changes ([`Repo::read_work`]),
//! grouped by the user ([`Group`]), then committed one group after another
//! ([`Repo::commit_groups`]).
//!
//! No file in the work tree is ever written. Each commit is built in an index of our own from the
//! exact bytes that were read, never from a patch that could land somewhere else, and the user's
//! own index is brought along after each commit only for the files that commit changed. So a
//! commit a hook refuses leaves everything as it was before that commit.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::discarded::OwnIndex;
use super::ops::MessageFile;
use super::patch::FilePatch;
use super::repo::Repo;
use super::runner::{Progress, Runner};
use super::{GitError, Mode};

/// A file cut into more pieces than this stays whole: nobody moves hundreds of pieces by hand.
const MAX_HUNKS: usize = 100;

/// One side of a changed file, as git's trees and index hold it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub mode: String,
    pub id: String,
    pub path: String,
}

fn lines(text: &[u8]) -> Vec<&[u8]> {
    text.split_inclusive(|c| *c == b'\n').collect()
}

/// A file whose hunks can be committed apart: its two versions, and which lines each hunk covers
/// in the old one and in the new one.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pieces {
    old: Vec<u8>,
    new: Vec<u8>,
    hunks: Vec<(Range<usize>, Range<usize>)>,
}

impl Pieces {
    /// The file with only the hunks `taken` says yes to.
    fn with(&self, taken: impl Fn(usize) -> bool) -> Vec<u8> {
        let (old, new) = (lines(&self.old), lines(&self.new));
        let part = |all: &[&[u8]], r: Range<usize>| all.get(r).unwrap_or_default().concat();
        let (mut out, mut at) = (Vec::new(), 0);
        for (ix, (o, n)) in self.hunks.iter().enumerate() {
            out.extend(part(&old, at..o.start));
            out.extend(match taken(ix) {
                true => part(&new, n.clone()),
                false => part(&old, o.clone()),
            });
            at = o.end;
        }
        out.extend(part(&old, at..old.len()));
        out
    }
}

/// One changed file: from the last commit to the work tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangedFile {
    pub old: Option<Entry>,
    pub new: Option<Entry>,
    /// Its diff, as text to read; only the line numbers in it are used to build anything.
    pub patch: String,
    pub binary: bool,
    pub added: usize,
    pub removed: usize,
    pieces: Option<Pieces>,
}

impl ChangedFile {
    /// Where the file is now, or was before it was deleted.
    pub fn path(&self) -> &str {
        let side = self.new.as_ref().or(self.old.as_ref());
        side.map_or("", |e| e.path.as_str())
    }

    fn paths(&self) -> impl Iterator<Item = &str> {
        [&self.old, &self.new]
            .into_iter()
            .flatten()
            .map(|e| e.path.as_str())
    }
}

/// The smallest thing that can be put in a commit: one hunk of one file, or whole files.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// Indexes into [`Work::files`]; more than one only when they cannot be apart.
    pub files: Vec<usize>,
    pub hunk: Option<usize>,
}

/// The uncommitted work as it was read. A change is named by its index in `changes`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// The branch checked out, as its full ref; `None` when HEAD is detached.
    pub branch: Option<String>,
    /// The commit it sits on; `None` before the first one.
    pub base: Option<String>,
    /// The tree holding what was staged.
    pub staged: String,
    /// The tree holding every file as it was read.
    pub tree: String,
    pub files: Vec<ChangedFile>,
    pub changes: Vec<Change>,
}

impl Work {
    pub fn path(&self, change: usize) -> &str {
        let file = self.changes.get(change).and_then(|c| c.files.first());
        file.map_or("", |f| self.files[*f].path())
    }

    /// Which piece of its file a change is, and of how many, counted from 1.
    pub fn piece(&self, change: usize) -> Option<(usize, usize)> {
        let c = self.changes.get(change)?;
        let pieces = self.files[*c.files.first()?].pieces.as_ref()?;
        Some((c.hunk? + 1, pieces.hunks.len()))
    }

    /// The change's diff, without the `diff --git` lines.
    pub fn text(&self, change: usize) -> String {
        let Some(c) = self.changes.get(change) else {
            return String::new();
        };
        let mut out = String::new();
        for f in &c.files {
            let patch = &self.files[*f].patch;
            let mut hunks = split_hunks(patch);
            match c.hunk {
                Some(h) if h < hunks.len() => out.push_str(hunks.swap_remove(h)),
                _ => out.push_str(patch),
            }
        }
        out
    }

    /// The changes the file at `ix` is in: its hunks, in order, or the one it is part of.
    pub fn of_file(&self, ix: usize) -> Vec<usize> {
        (0..self.changes.len())
            .filter(|c| self.changes[*c].files.contains(&ix))
            .collect()
    }
}

/// What a change does, without where: a hunk keeps its lines and loses its place, so it is
/// recognised after others in its file were committed.
fn body(text: &str) -> String {
    let hunks = split_hunks(text);
    if hunks.is_empty() {
        return text.to_string();
    }
    let lines = |h: &&str| h.split_inclusive('\n').skip(1).collect::<String>();
    hunks.iter().map(lines).collect()
}

/// `groups` over the work as it is now, after some of it was committed or edited: each change
/// that is still there keeps its commit, and one that is gone or different leaves it. A group
/// keeps its message even with nothing left in it. Pure.
pub fn carry(was: &Work, now: &Work, groups: &[Group]) -> Vec<Group> {
    let mut there: HashMap<(&str, String), Vec<usize>> = HashMap::new();
    for id in (0..now.changes.len()).rev() {
        let key = (now.path(id), body(&now.text(id)));
        there.entry(key).or_default().push(id);
    }
    let mut out = groups.to_vec();
    for g in &mut out {
        let find = |id: &usize| there.get_mut(&(was.path(*id), body(&was.text(*id))))?.pop();
        g.changes = g.changes.iter().filter_map(find).collect();
        g.changes.sort_unstable();
    }
    out
}

/// One commit to be made.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Group {
    pub message: String,
    /// Indexes into [`Work::changes`].
    pub changes: Vec<usize>,
}

#[derive(Debug, thiserror::Error)]
pub enum SplitError {
    #[error("a merge, rebase or other operation is not finished")]
    Unfinished,
    #[error("there are files in conflict")]
    Conflicts,
    #[error("the files or the branch changed since this was planned")]
    Changed,
    #[error("commit {0} has no message")]
    NoMessage(usize),
    #[error("commit {0} has no changes")]
    NoChanges(usize),
    #[error("change {0} is in two commits")]
    Twice(usize),
    #[error("there is no change {0}")]
    Unknown(usize),
    #[error("there is nothing to commit")]
    Nothing,
    #[error("{0}")]
    Git(#[from] GitError),
}

/// Every change in at most one group, every group with a message and at least one change.
/// Numbers in the errors count from 1. Pure.
pub fn check(groups: &[Group], changes: usize) -> Result<(), SplitError> {
    if groups.is_empty() {
        return Err(SplitError::Nothing);
    }
    let mut seen = HashSet::new();
    for (ix, g) in groups.iter().enumerate() {
        if g.message.trim().is_empty() {
            return Err(SplitError::NoMessage(ix + 1));
        }
        if g.changes.is_empty() {
            return Err(SplitError::NoChanges(ix + 1));
        }
        for c in &g.changes {
            if *c >= changes {
                return Err(SplitError::Unknown(c + 1));
            }
            if !seen.insert(*c) {
                return Err(SplitError::Twice(c + 1));
            }
        }
    }
    Ok(())
}

/// What came of it: the commits made, in order, and why it stopped before the last, if it did.
#[derive(Debug, Default)]
pub struct Made {
    pub commits: Vec<String>,
    pub stopped: Option<GitError>,
}

/// A record of `diff-tree --raw -z`; a side that is not there is `None`.
type Raw = (Option<Entry>, Option<Entry>);

/// The text up to the next NUL, taken off the front of `rest`.
fn field(rest: &mut &[u8]) -> Result<String, GitError> {
    let bad = |detail: &str| GitError::Parse {
        what: "diff-tree",
        detail: detail.into(),
    };
    let end = rest.iter().position(|b| *b == 0);
    let end = end.ok_or_else(|| bad("a record is cut short"))?;
    let text = std::str::from_utf8(&rest[..end]).map_err(|_| bad("a file's name is not text"))?;
    *rest = &rest[end + 1..];
    Ok(text.to_string())
}

/// Reads the raw records at the start of `diff-tree -z --raw [-p]`, and what follows them.
fn parse_raw(out: &[u8]) -> Result<(Vec<Raw>, &[u8]), GitError> {
    let mut rest = out;
    let mut all = Vec::new();
    while rest.first() == Some(&b':') {
        let meta = field(&mut rest)?;
        let parts: Vec<&str> = meta[1..].split(' ').collect();
        let [old_mode, new_mode, old_id, new_id, status] = parts[..] else {
            return Err(GitError::Parse {
                what: "diff-tree",
                detail: meta,
            });
        };
        let from = field(&mut rest)?;
        let to = match status.starts_with(['R', 'C']) {
            true => field(&mut rest)?,
            false => from.clone(),
        };
        let side = |mode: &str, id: &str, path: String| {
            (mode != "000000").then(|| Entry {
                mode: mode.into(),
                id: id.into(),
                path,
            })
        };
        all.push((side(old_mode, old_id, from), side(new_mode, new_id, to)));
    }
    Ok((all, rest))
}

/// Cuts the patches that follow the raw records, one per `diff --git` line. A hunk's lines all
/// start with a sign or a space, so that line is always a header.
fn parse_patches(text: &[u8]) -> Vec<&[u8]> {
    const START: &[u8] = b"diff --git ";
    let mut starts = Vec::new();
    let mut at = 0;
    for line in text.split_inclusive(|b| *b == b'\n') {
        // The first patch follows the raw records' own ending.
        let lead = line.iter().take_while(|b| **b == 0).count();
        if line[lead..].starts_with(START) {
            starts.push(at + lead);
        }
        at += line.len();
    }
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    let ends: Vec<usize> = ends.collect();
    starts
        .iter()
        .zip(ends)
        .map(|(from, to)| &text[*from..to])
        .collect()
}

/// A patch's hunks, each from its `@@` line on.
fn split_hunks(patch: &str) -> Vec<&str> {
    let mut starts = Vec::new();
    let mut at = 0;
    for line in patch.split_inclusive('\n') {
        if line.starts_with("@@ ") {
            starts.push(at);
        }
        at += line.len();
    }
    let ends: Vec<usize> = starts.iter().skip(1).copied().chain([at]).collect();
    starts
        .iter()
        .zip(ends)
        .map(|(from, to)| &patch[*from..to])
        .collect()
}

/// The lines a hunk covers on one side, counted from 0. A side with none names the line before.
fn covers(start: usize, count: usize) -> Range<usize> {
    let from = if count == 0 {
        start
    } else {
        start.saturating_sub(1)
    };
    from..from + count
}

/// The file at `f` as separate hunks, or `None` when it has to stay whole. Checked by putting it
/// back together: with every hunk it is the new file, and with none the old one.
fn pieces(f: &ChangedFile, old: Vec<u8>, new: Vec<u8>) -> Option<Pieces> {
    let hunks = FilePatch::parse(&f.patch).ok()?.hunks;
    let p = Pieces {
        old,
        new,
        hunks: hunks
            .iter()
            .map(|h| {
                (
                    covers(h.old_start, h.old_count),
                    covers(h.new_start, h.new_count),
                )
            })
            .collect(),
    };
    let whole = p.with(|_| true) == p.new && p.with(|_| false) == p.old;
    (whole && split_hunks(&f.patch).len() == p.hunks.len()).then_some(p)
}

/// Whether the two versions could be committed hunk by hunk, before their text is read.
fn splits(f: &ChangedFile) -> bool {
    let (Some(old), Some(new)) = (&f.old, &f.new) else {
        return false;
    };
    let hunks = split_hunks(&f.patch).len();
    !f.binary
        && old.path == new.path
        && old.mode == new.mode
        && old.mode.starts_with("100")
        && (2..=MAX_HUNKS).contains(&hunks)
}

/// The changes `files` come to: hunks where a file splits, whole files where not. A file that
/// makes way for a folder of its name (or the other way round) goes with what replaces it.
fn changes(files: &[ChangedFile]) -> Vec<Change> {
    let gone: HashMap<&str, usize> = files
        .iter()
        .enumerate()
        .filter(|(_, f)| f.new.is_none())
        .map(|(ix, f)| (f.path(), ix))
        .collect();
    let mut joined: HashMap<usize, usize> = HashMap::new();
    for (ix, f) in files.iter().enumerate().filter(|(_, f)| f.old.is_none()) {
        let above = f
            .path()
            .match_indices('/')
            .find_map(|(at, _)| gone.get(&f.path()[..at]));
        if let Some(file) = above {
            joined.insert(ix, *file);
        }
        let folder = format!("{}/", f.path());
        for (path, old) in &gone {
            if path.starts_with(&folder) {
                joined.insert(*old, ix);
            }
        }
    }
    let mut out: Vec<Change> = Vec::new();
    for (ix, f) in files.iter().enumerate() {
        if joined.contains_key(&ix) {
            continue;
        }
        match &f.pieces {
            Some(p) => out.extend((0..p.hunks.len()).map(|h| Change {
                files: vec![ix],
                hunk: Some(h),
            })),
            None => {
                let mut with: Vec<usize> = joined
                    .iter()
                    .filter(|(_, to)| **to == ix)
                    .map(|(from, _)| *from)
                    .collect();
                with.sort_unstable();
                with.insert(0, ix);
                out.push(Change {
                    files: with,
                    hunk: None,
                });
            }
        }
    }
    out
}

/// The index's own entries by path, or `None` when some are in conflict.
fn parse_index(out: &[u8]) -> Option<HashMap<String, (String, String)>> {
    let text = String::from_utf8_lossy(out);
    let mut all = HashMap::new();
    for e in text.split('\0').filter(|e| !e.is_empty()) {
        let (meta, path) = e.split_once('\t')?;
        let mut meta = meta.split(' ');
        let (mode, id, stage) = (meta.next()?, meta.next()?, meta.next()?);
        if stage != "0" {
            return None;
        }
        all.insert(path.to_string(), (mode.to_string(), id.to_string()));
    }
    Some(all)
}

/// The input of `update-index -z --index-info`: removals first, so a folder can take the place
/// of a file.
fn index_info(entries: &[(String, Option<(String, String)>)], id_len: usize) -> Vec<u8> {
    let mut out = String::new();
    for (path, _) in entries.iter().filter(|(_, e)| e.is_none()) {
        out.push_str(&format!("0 {}\t{path}\0", "0".repeat(id_len)));
    }
    for (path, e) in entries {
        if let Some((mode, id)) = e {
            out.push_str(&format!("{mode} {id}\t{path}\0"));
        }
    }
    out.into_bytes()
}

fn text_of(out: &[u8]) -> String {
    String::from_utf8_lossy(out).trim().to_string()
}

/// `git` reading and writing `index` in place of the user's.
fn on_index(git: &Runner, index: &OwnIndex) -> Runner {
    let mut git = git.clone();
    git.env.push((
        "GIT_INDEX_FILE".into(),
        index.path().as_os_str().to_os_string(),
    ));
    git
}

impl Repo {
    async fn head_commit(&self) -> Result<Option<String>, GitError> {
        let args = ["rev-parse", "--verify", "-q", "HEAD^{commit}"];
        let out = self
            .git
            .run_accepting_with_input_async(args, Mode::Background, None, &[0, 1])
            .await?;
        let id = text_of(&out);
        Ok((!id.is_empty()).then_some(id))
    }

    /// The branch HEAD is on, one with no commits yet included. `None` when it is detached.
    async fn attached_branch(&self) -> Result<Option<String>, GitError> {
        let args = ["symbolic-ref", "--quiet", "HEAD"];
        let out = self
            .git
            .run_accepting_with_input_async(args, Mode::Background, None, &[0, 1])
            .await?;
        let name = text_of(&out);
        Ok((!name.is_empty()).then_some(name))
    }

    /// The tree of `commit`, or git's empty one before the first commit.
    async fn tree_of(&self, commit: Option<&str>) -> Result<String, GitError> {
        let out = match commit {
            Some(c) => {
                let tree = format!("{c}^{{tree}}");
                let args = ["rev-parse", "--verify", &tree];
                self.git.run_async(args, Mode::Background).await?
            }
            None => {
                let args = ["hash-object", "-w", "-t", "tree", "--stdin"];
                self.git
                    .run_with_input_async(args, Mode::Background, Some(b""))
                    .await?
            }
        };
        Ok(text_of(&out))
    }

    /// A copy of the user's index, so git need not read every file again. With the time of the
    /// original: git reads a file again when it is as new as the index, as an edit in the same
    /// second may not show otherwise, and a newer copy would switch that off.
    async fn copy_index(&self) -> Result<OwnIndex, GitError> {
        let from = self.git_path("index").await?;
        let own = OwnIndex::new();
        let to = own.path().to_path_buf();
        let copy = move || {
            let time = std::fs::metadata(&from)?.modified()?;
            std::fs::copy(&from, &to)?;
            let copy = std::fs::File::options().write(true).open(&to)?;
            copy.set_modified(time)
        };
        let copied = crate::offload::unblock(move || match copy() {
            // A new repository has none yet.
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        });
        copied.await.map_err(GitError::Other)?;
        Ok(own)
    }

    async fn index_entries(&self) -> Result<HashMap<String, (String, String)>, SplitError> {
        let args = ["ls-files", "-s", "-z"];
        let out = self.git.run_async(args, Mode::Background).await?;
        parse_index(&out).ok_or(SplitError::Conflicts)
    }

    /// The text of `ids`, in one process.
    async fn blobs(&self, ids: &[&str]) -> Result<Vec<Vec<u8>>, GitError> {
        let asked: String = ids.iter().map(|id| format!("{id}\n")).collect();
        let out = self
            .git
            .run_with_input_async(
                ["cat-file", "--batch"],
                Mode::Background,
                Some(asked.as_bytes()),
            )
            .await?;
        let bad = || GitError::Parse {
            what: "cat-file",
            detail: "an object is cut short".into(),
        };
        let mut rest = &out[..];
        let mut all = Vec::new();
        for _ in ids {
            let end = rest.iter().position(|b| *b == b'\n').ok_or_else(bad)?;
            let head = String::from_utf8_lossy(&rest[..end]).into_owned();
            let size = head
                .rsplit(' ')
                .next()
                .and_then(|n| n.parse::<usize>().ok());
            let from = end + 1;
            let to = from + size.ok_or_else(bad)?;
            all.push(rest.get(from..to).ok_or_else(bad)?.to_vec());
            rest = rest.get(to + 1..).ok_or_else(bad)?;
        }
        Ok(all)
    }

    /// Everything not committed yet, untracked files included, as changes that can be committed
    /// apart. Adds objects to the repository; changes nothing else.
    pub async fn read_work(&self) -> Result<Work, SplitError> {
        if self.in_progress().await?.is_some() {
            return Err(SplitError::Unfinished);
        }
        let staged = self.index_entries().await?;
        let branch = self.attached_branch().await?;
        let base = self.head_commit().await?;
        let before = self.tree_of(base.as_deref()).await?;
        let index = self.copy_index().await?;
        let own = on_index(&self.git, &index);
        let as_staged = text_of(&own.run_async(["write-tree"], Mode::Background).await?);
        let mut add: Vec<String> = ["add", "-A", "--", ":/"].map(String::from).to_vec();
        add.extend(self.worktree_excludes().await?);
        own.run_async(add, Mode::Background).await?;
        let tree = text_of(&own.run_async(["write-tree"], Mode::Background).await?);
        let mut files = self.changed_files(&before, &tree).await?;
        // A file staged in part has a third version, only in the index: it goes as a whole.
        let in_part = |f: &ChangedFile| {
            f.paths().any(|p| {
                let at = |e: &Option<Entry>| {
                    let e = e.as_ref().filter(|e| e.path == p);
                    e.map(|e| (e.mode.clone(), e.id.clone()))
                };
                let now = staged.get(p).cloned();
                now != at(&f.old) && now != at(&f.new)
            })
        };
        let split: Vec<usize> = (0..files.len())
            .filter(|ix| splits(&files[*ix]) && !in_part(&files[*ix]))
            .collect();
        let ids: Vec<String> = split
            .iter()
            .flat_map(|ix| [&files[*ix].old, &files[*ix].new])
            .flatten()
            .map(|e| e.id.clone())
            .collect();
        if !ids.is_empty() {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            let mut texts = self.blobs(&ids).await?.into_iter();
            for ix in split {
                let (Some(old), Some(new)) = (texts.next(), texts.next()) else {
                    break;
                };
                files[ix].pieces = pieces(&files[ix], old, new);
            }
        }
        Ok(Work {
            branch,
            base,
            staged: as_staged,
            tree,
            changes: changes(&files),
            files,
        })
    }

    async fn changed_files(&self, from: &str, to: &str) -> Result<Vec<ChangedFile>, GitError> {
        let args = [
            "diff-tree",
            "-r",
            "-M",
            "-z",
            "--raw",
            "-p",
            "-U3",
            "--inter-hunk-context=0",
            "--no-abbrev",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            from,
            to,
        ];
        let out = self.git.run_async(args, Mode::Background).await?;
        let (raw, rest) = parse_raw(&out)?;
        let patches = parse_patches(rest);
        // A file that became a link (or the like) shows as one removed and one added.
        let kind = |e: &Option<Entry>| e.as_ref().map(|e| e.mode[..2].to_string());
        let shown = |(old, new): &Raw| match (kind(old), kind(new)) {
            (Some(a), Some(b)) if a != b => 2,
            _ => 1,
        };
        if raw.iter().map(shown).sum::<usize>() != patches.len() {
            return Err(GitError::Parse {
                what: "diff-tree",
                detail: "the files and their changes do not match".into(),
            });
        }
        let mut patches = patches.into_iter();
        let mut files = Vec::new();
        for r in raw {
            let patch: Vec<u8> = patches
                .by_ref()
                .take(shown(&r))
                .collect::<Vec<_>>()
                .concat();
            let patch = String::from_utf8_lossy(&patch).into_owned();
            let hunks = split_hunks(&patch);
            let count = |sign: char| {
                let lines = hunks.iter().flat_map(|h| h.lines().skip(1));
                lines.filter(|l| l.starts_with(sign)).count()
            };
            files.push(ChangedFile {
                binary: hunks.is_empty() && patch.contains("\nBinary files "),
                added: count('+'),
                removed: count('-'),
                old: r.0,
                new: r.1,
                patch,
                pieces: None,
            });
        }
        Ok(files)
    }

    /// Makes one commit per group, in order, from `work` as it was read. Refused before anything
    /// when the files, the index or the branch changed since. A commit that fails (a hook, a
    /// signature) or a cancel stops it there: the commits already made stay, and everything else
    /// is as it was. Hooks run for each commit, as they always do.
    pub async fn commit_groups(
        &self,
        work: &Work,
        groups: &[Group],
        progress: &Progress,
    ) -> Result<Made, SplitError> {
        check(groups, work.changes.len())?;
        if self.read_work().await? != *work {
            return Err(SplitError::Changed);
        }
        let staged = self.index_entries().await?;
        let index = self.copy_index().await?;
        let own = on_index(&self.git, &index);
        let start = match &work.base {
            Some(b) => vec!["read-tree", "--reset", b],
            None => vec!["read-tree", "--empty"],
        };
        own.run_async(start, Mode::Background).await?;
        let mut made = Made::default();
        let mut done: HashSet<usize> = HashSet::new();
        let mut head = work.base.clone();
        for g in groups {
            done.extend(&g.changes);
            match self
                .commit_group(work, g, &done, &own, &head, progress)
                .await
            {
                Ok(id) => {
                    head = Some(id.clone());
                    made.commits.push(id);
                }
                Err(e) => {
                    made.stopped = Some(e);
                    break;
                }
            }
            let synced = self
                .follow_commit(work, &staged, &done, &made.commits)
                .await;
            if let Err(e) = synced {
                made.stopped = Some(e);
                break;
            }
        }
        Ok(made)
    }

    async fn commit_group(
        &self,
        work: &Work,
        group: &Group,
        done: &HashSet<usize>,
        own: &Runner,
        head: &Option<String>,
        progress: &Progress,
    ) -> Result<String, GitError> {
        if progress.is_cancelled() {
            return Err(GitError::Cancelled);
        }
        // Two branches can be at the same commit, so where HEAD points is asked as well.
        if self.attached_branch().await? != work.branch || self.head_commit().await? != *head {
            return Err(GitError::Other(
                "the branch changed while the commits were being made".into(),
            ));
        }
        let mut entries = Vec::new();
        let files: HashSet<usize> = group
            .changes
            .iter()
            .flat_map(|c| work.changes[*c].files.iter().copied())
            .collect();
        for ix in files {
            entries.extend(self.entries_for(work, ix, done).await?);
        }
        let info = index_info(&entries, self.format.hex_len());
        own.run_with_input_async(
            ["update-index", "-z", "--index-info"],
            Mode::Background,
            Some(&info),
        )
        .await?;
        let file = MessageFile::new(&group.message).map_err(|e| GitError::Other(e.to_string()))?;
        let name = file.path.to_string_lossy().into_owned();
        own.run_streaming_async(["commit", "-F", &name], Mode::User, progress)
            .await?;
        let now = self.head_commit().await?;
        now.filter(|n| Some(n) != head.as_ref())
            .ok_or_else(|| GitError::Other("git made no commit".into()))
    }

    /// What the next commit holds for one file, with the changes in `done` in it.
    async fn entries_for(
        &self,
        work: &Work,
        ix: usize,
        done: &HashSet<usize>,
    ) -> Result<Vec<(String, Option<(String, String)>)>, GitError> {
        let f = &work.files[ix];
        let of = |e: &Entry| (e.path.clone(), Some((e.mode.clone(), e.id.clone())));
        let mine = work.of_file(ix);
        if let (Some(p), Some(new)) = (&f.pieces, &f.new)
            && !mine.iter().all(|c| done.contains(c))
        {
            let text = p.with(|h| mine.get(h).is_some_and(|c| done.contains(c)));
            let args = ["hash-object", "-w", "--stdin"];
            let out = self
                .git
                .run_with_input_async(args, Mode::Background, Some(&text))
                .await?;
            return Ok(vec![(
                new.path.clone(),
                Some((new.mode.clone(), text_of(&out))),
            )]);
        }
        let mut out: Vec<_> = f.new.iter().map(of).collect();
        if let Some(old) = &f.old
            && f.new.as_ref().is_none_or(|n| n.path != old.path)
        {
            out.push((old.path.clone(), None));
        }
        Ok(out)
    }

    /// Brings the user's index along after a commit, for the files that commit changed: one that
    /// had nothing staged, or is now committed in full, matches the commit. What was staged of a
    /// file and is not committed yet stays staged, and so does anything staged since the start
    /// (`before`): a hook can take minutes.
    async fn follow_commit(
        &self,
        work: &Work,
        before: &HashMap<String, (String, String)>,
        done: &HashSet<usize>,
        commits: &[String],
    ) -> Result<(), GitError> {
        let Some(last) = commits.last() else {
            return Ok(());
        };
        let earlier = commits.len().checked_sub(2).map(|ix| commits[ix].as_str());
        let from = self.tree_of(earlier.or(work.base.as_deref())).await?;
        let args = [
            "diff-tree",
            "-r",
            "-z",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            &from,
            last,
        ];
        let out = self.git.run_async(args, Mode::Background).await?;
        let (raw, _) = parse_raw(&out)?;
        let staged = self
            .index_entries()
            .await
            .map_err(|e| GitError::Other(e.to_string()))?;
        let in_full: HashSet<&str> = (0..work.files.len())
            .filter(|ix| work.of_file(*ix).iter().all(|c| done.contains(c)))
            .flat_map(|ix| work.files[ix].paths())
            .collect();
        let entry = |e: Option<Entry>| e.map(|e| (e.mode, e.id));
        let entries: Vec<_> = raw
            .into_iter()
            .filter_map(|(old, new)| {
                let path = new.as_ref().or(old.as_ref())?.path.clone();
                let now = staged.get(&path);
                let committed = in_full.contains(path.as_str()) && now == before.get(&path);
                (now.cloned() == entry(old) || committed).then(|| (path, entry(new)))
            })
            .collect();
        let info = index_info(&entries, self.format.hex_len());
        self.git
            .run_with_input_async(
                ["update-index", "-z", "--index-info"],
                Mode::User,
                Some(&info),
            )
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
#[path = "split_commits/tests.rs"]
mod tests;
