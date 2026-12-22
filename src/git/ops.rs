//! Typed write operations the user starts: stage, unstage, discard, apply a patch, commit (push is
//! in `branch_ops`).
//! Every one runs in `Mode::User` through the repository's `Runner`; paths always follow `--`, and a
//! commit message goes through a file (`git commit -F`), never an argument.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::repo::Repo;
use super::status::{Change, FileEntry, FileState};
use super::{GitError, Mode};

/// Where a built patch is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApplyTo {
    /// `git apply --cached`: stage.
    Index,
    /// `git apply --cached -R`: unstage.
    IndexReverse,
    /// `git apply -R`: discard from the working tree.
    WorktreeReverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommitOptions {
    pub amend: bool,
    /// `--no-verify`: skip the pre-commit and commit-msg hooks for this commit.
    pub skip_hooks: bool,
}

/// The pathspec for the whole work tree.
const TOP: &str = ":/";

/// The pathspec for one path from the work tree's top, its `*` and `[` taken as they are.
fn literal(path: &str) -> String {
    format!(":(top,literal){path}")
}

fn with_paths(mut args: Vec<String>, paths: &[String]) -> Vec<String> {
    args.push("--".into());
    args.extend(paths.iter().cloned());
    args
}

fn commit_args(file: &MessageFile, opts: CommitOptions) -> Vec<String> {
    let mut args = vec!["commit".to_string(), "-F".into()];
    args.push(file.path.to_string_lossy().into_owned());
    if opts.amend {
        args.push("--amend".into());
    }
    if opts.skip_hooks {
        args.push("--no-verify".into());
    }
    args
}

fn strs(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

impl Repo {
    /// The editor the user set for git (`core.editor`), if any: "Open in external editor" uses
    /// it before the OS default program.
    pub async fn core_editor(&self) -> Result<Option<String>, GitError> {
        let out = self
            .git
            .run_accepting_with_input_async(
                ["config", "--get", "core.editor"],
                Mode::Background,
                None,
                &[0, 1],
            )
            .await?;
        let editor = String::from_utf8_lossy(&out).trim().to_string();
        Ok((!editor.is_empty()).then_some(editor))
    }

    async fn write(&self, args: Vec<String>) -> Result<(), GitError> {
        self.git.run_async(args, Mode::User).await.map(|_| ())
    }

    /// Stages files, including deletions.
    pub async fn stage(&self, paths: &[String]) -> Result<(), GitError> {
        let mut paths = paths.to_vec();
        // Only a folder can hold a worktree, and a worktree is never staged.
        if paths.iter().any(|p| p == TOP || self.root.join(p).is_dir()) {
            paths.extend(self.worktree_excludes().await?);
        }
        self.write(with_paths(strs(&["add", "-A"]), &paths)).await
    }

    /// Opens one file's change in the user's own diff tool (`git difftool -y`, git's
    /// `diff.tool` setting), the staged change when `staged`.
    pub async fn open_difftool(&self, path: &str, staged: bool) -> Result<(), GitError> {
        let mut args = vec!["difftool", "-y"];
        if staged {
            args.push("--cached");
        }
        args.extend(["--", path]);
        self.git.run_async(args, Mode::User).await.map(|_| ())
    }

    pub async fn stage_all(&self) -> Result<(), GitError> {
        self.stage(&[TOP.to_string()]).await
    }

    /// Unstages files (works before the first commit too).
    pub async fn unstage(&self, paths: &[String]) -> Result<(), GitError> {
        self.write(with_paths(strs(&["reset", "-q"]), paths)).await
    }

    /// Stages everything under `folder`, by the files that changed there. Files in conflict are
    /// left: staging one would record it as resolved, and `git add` does so even for one an
    /// exclude pathspec names (git 2.56).
    pub async fn stage_folder(&self, folder: &str) -> Result<(), GitError> {
        let under = format!("{folder}/");
        let files = self.status().await?.files.into_iter().filter(|f| {
            f.is_unstaged()
                && !matches!(f.state, FileState::Conflicted { .. })
                && f.path.starts_with(&under)
        });
        // On stdin: a folder can hold more files than a command line takes.
        let list: String = files.map(|f| literal(&f.path) + "\0").collect();
        if list.is_empty() {
            return Ok(());
        }
        let args = strs(&["add", "-A", "--pathspec-from-file=-", "--pathspec-file-nul"]);
        self.git
            .run_accepting_with_input_async(args, Mode::User, Some(list.as_bytes()), &[0])
            .await
            .map(|_| ())
    }

    /// Unstages everything under `folder`; the files keep their changes.
    pub async fn unstage_folder(&self, folder: &str) -> Result<(), GitError> {
        self.write(with_paths(strs(&["reset", "-q"]), &[literal(folder)]))
            .await
    }

    pub async fn unstage_all(&self) -> Result<(), GitError> {
        self.write(strs(&["reset", "-q"])).await
    }

    /// Throws away a file's changes. From the unstaged list (`staged = false`) only the working
    /// tree is reset to the index; from the staged list both go back to HEAD. An untracked file is
    /// deleted, and a newly added one is removed from the index, then deleted. The file as it
    /// was is saved first (`git::discarded`), for Undo and the timeline to put back; returns the
    /// saved commit.
    pub async fn discard(
        &self,
        entry: &FileEntry,
        staged: bool,
    ) -> Result<Option<String>, GitError> {
        let added = matches!(
            entry.state,
            FileState::Tracked {
                index: Change::Added,
                ..
            }
        );
        let saved = match entry.state {
            FileState::Conflicted { .. } | FileState::Ignored => None,
            _ => self.save_file(&entry.path, staged || added).await?,
        };
        let path = vec![entry.path.clone()];
        match &entry.state {
            FileState::Untracked => {
                self.write(with_paths(strs(&["clean", "-f", "-q"]), &path))
                    .await
            }
            FileState::Tracked {
                index: Change::Added,
                ..
            } => {
                self.write(with_paths(strs(&["rm", "--cached", "-q", "-f"]), &path))
                    .await?;
                self.write(with_paths(strs(&["clean", "-f", "-q"]), &path))
                    .await
            }
            FileState::Tracked { index, .. } if staged && *index != Change::Unmodified => {
                let mut paths = path;
                paths.extend(entry.orig_path.clone());
                self.write(with_paths(
                    strs(&["restore", "--staged", "--worktree", "--source=HEAD"]),
                    &paths,
                ))
                .await
            }
            FileState::Tracked { .. } => {
                self.write(with_paths(strs(&["restore", "--worktree"]), &path))
                    .await
            }
            FileState::Conflicted { .. } | FileState::Ignored => Err(GitError::Other(
                "conflicted and ignored files are not discarded here".into(),
            )),
        }?;
        Ok(saved)
    }

    /// Stages (or, with `stage` false, unstages) only the changed lines of `path` numbered
    /// `from..=to` (N2c): the same partial patch the diff's line selection builds, applied with
    /// `git apply --cached`. Returns how many changed lines it took (0: nothing there).
    pub async fn stage_lines(
        &self,
        path: &str,
        from: usize,
        to: usize,
        stage: bool,
    ) -> Result<usize, GitError> {
        use super::diff::PatchSource;
        use super::patch::{Direction, FilePatch, PatchError};
        let source = if stage {
            PatchSource::Unstaged { path: path.into() }
        } else {
            PatchSource::Staged { path: path.into() }
        };
        let text = self
            .patch_with_context(&source, None, super::diff::Whitespace::default())
            .await?;
        if text.trim().is_empty() {
            return Ok(0);
        }
        let fp = FilePatch::parse(&text).map_err(|e| GitError::Other(e.to_string()))?;
        let lines = fp.changes_numbered(from, to);
        if lines.is_empty() {
            return Ok(0);
        }
        let (dir, to_side) = if stage {
            (Direction::Forward, ApplyTo::Index)
        } else {
            (Direction::Reverse, ApplyTo::IndexReverse)
        };
        let patch = fp
            .select(&lines, dir)
            .map_err(|e: PatchError| GitError::Other(e.to_string()))?;
        self.apply(&patch, to_side).await?;
        Ok(lines.len())
    }

    /// The text of the file `commit.template` names (N2g), read through the user's git config
    /// (`--path` expands `~`; a relative path is from the work tree). None when unset or
    /// unreadable.
    pub async fn commit_template(&self) -> Option<String> {
        let out = self
            .git
            .run_async(
                ["config", "--path", "--get", "commit.template"],
                Mode::Background,
            )
            .await
            .ok()?;
        let path = String::from_utf8_lossy(&out).trim().to_string();
        if path.is_empty() {
            return None;
        }
        let p = std::path::Path::new(&path);
        let p = if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.root.join(p)
        };
        std::fs::read_to_string(p).ok()
    }

    /// Applies a patch built by `git::patch`, fed on stdin.
    pub async fn apply(&self, patch: &str, to: ApplyTo) -> Result<(), GitError> {
        let mut args = strs(&["apply", "--whitespace=nowarn"]);
        match to {
            ApplyTo::Index => args.push("--cached".into()),
            ApplyTo::IndexReverse => args.extend(strs(&["--cached", "-R"])),
            ApplyTo::WorktreeReverse => args.push("-R".into()),
        }
        args.push("-".into());
        self.git
            .run_with_input_async(args, Mode::User, Some(patch.as_bytes()))
            .await
            .map(|_| ())
    }

    /// Commits with `message`, written to a temporary file for `git commit -F`. Signing, sign-off
    /// and hooks follow the user's git config.
    #[cfg(test)]
    pub fn commit(&self, message: &str, opts: CommitOptions) -> Result<(), GitError> {
        let file = MessageFile::new(message).map_err(|e| GitError::Other(e.to_string()))?;
        smol::block_on(self.write(commit_args(&file, opts)))
    }

    /// As [`Repo::commit`], streaming what git and its hooks write (pre-commit, commit-msg) into
    /// `progress`, so a slow hook's output is seen while it runs.
    pub async fn commit_streamed(
        &self,
        message: &str,
        opts: CommitOptions,
        progress: &super::runner::Progress,
    ) -> Result<(), GitError> {
        let file = MessageFile::new(message).map_err(|e| GitError::Other(e.to_string()))?;
        self.git
            .run_streaming_async(commit_args(&file, opts), Mode::User, progress)
            .await
            .map(|_| ())
    }

    /// The full message of HEAD (to prefill an amend).
    pub async fn last_message(&self) -> Result<String, GitError> {
        let out = self
            .git
            .run_async(["log", "-1", "--format=%B", "HEAD", "--"], Mode::Background)
            .await?;
        Ok(String::from_utf8_lossy(&out).trim_end().to_string())
    }

    /// Reads a working-tree file (for the conflict-marker check).
    pub fn read_worktree_file(&self, path: &str) -> Option<String> {
        std::fs::read(self.root.join(path))
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    /// Appends `pattern` to the work tree's top-level `.gitignore` (a normal working file).
    pub fn add_to_gitignore(&self, pattern: &str) -> std::io::Result<()> {
        let file = self.root.join(".gitignore");
        let existing = std::fs::read_to_string(&file).unwrap_or_default();
        std::fs::write(&file, append_ignore(&existing, pattern))
    }
}

/// `existing` with `pattern` on a line of its own, unless it is already there.
pub fn append_ignore(existing: &str, pattern: &str) -> String {
    if existing
        .lines()
        .any(|l| l.trim_end_matches('\r') == pattern)
    {
        return existing.to_string();
    }
    let mut out = existing.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(pattern);
    out.push('\n');
    out
}

/// The `.gitignore` choices for a file: (what it ignores, pattern). The file itself and its folder
/// are anchored to the top (`/`); an extension matches everywhere.
pub fn ignore_choices(path: &str) -> Vec<(IgnoreKind, String)> {
    let mut out = vec![(IgnoreKind::File, format!("/{}", escape_ignore(path)))];
    if let Some((dir, _)) = path.rsplit_once('/') {
        out.push((IgnoreKind::Folder, format!("/{}/", escape_ignore(dir))));
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    if let Some((stem, ext)) = name.rsplit_once('.')
        && !stem.is_empty()
        && !ext.is_empty()
    {
        out.push((IgnoreKind::Extension, format!("*.{}", escape_ignore(ext))));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IgnoreKind {
    File,
    Folder,
    Extension,
}

/// Escapes the characters `.gitignore` treats as patterns, so a name matches only itself.
fn escape_ignore(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    if out.ends_with(' ') {
        out.insert(out.len() - 1, '\\');
    }
    out
}

/// Whether `text` still has a conflict marker at the start of a line.
pub fn has_conflict_markers(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.trim_end_matches('\r');
        l.starts_with("<<<<<<<") || l.starts_with(">>>>>>>") || l == "======="
    })
}

/// A commit message in the OS temp dir, removed when dropped.
pub(crate) struct MessageFile {
    pub(crate) path: PathBuf,
}

impl MessageFile {
    pub(crate) fn new(message: &str) -> std::io::Result<Self> {
        static N: AtomicU64 = AtomicU64::new(0);
        let name = format!(
            "git-eze-message-{}-{}.txt",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, message)?;
        Ok(Self { path })
    }
}

impl Drop for MessageFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The user's editor (`core.editor`) as an argument vector with `file` last, or `None` when it
/// is empty. The setting is a shell command line; it is split here on spaces, with single and
/// double quotes grouping words and (except on Windows, where it separates folders) a backslash
/// escaping the next character outside single quotes, and run directly, never through a shell (not git, so not through `Runner`).
pub fn editor_argv(command: &str, file: &Path) -> Option<Vec<String>> {
    let mut argv = command_words(command)?;
    argv.push(file.to_string_lossy().into_owned());
    Some(argv)
}

/// A command line split into words as [`editor_argv`] does (quotes group, never a shell), or
/// `None` when it is empty (also the bisect test command, N2h).
pub fn command_words(command: &str) -> Option<Vec<String>> {
    let mut argv = Vec::new();
    let mut word = String::new();
    let mut in_word = false;
    let mut quote: Option<char> = None;
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some('\''), c) => word.push(c),
            (_, '\\') if !cfg!(windows) => {
                if let Some(n) = chars.next() {
                    word.push(n);
                }
                in_word = true;
            }
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                in_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if in_word {
                    argv.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            (None, c) => {
                word.push(c);
                in_word = true;
            }
        }
    }
    if in_word {
        argv.push(word);
    }
    if argv.is_empty() {
        return None;
    }
    Some(argv)
}

/// `words` as one line that [`command_words`] splits back into the same words.
pub fn join_words(words: &[String]) -> String {
    let one = |w: &String| {
        let bare = |c: char| c.is_alphanumeric() || "-_./:=@+,%{}".contains(c);
        let bare = |c: char| bare(c) || (cfg!(windows) && c == '\\');
        if !w.is_empty() && w.chars().all(bare) {
            return w.clone();
        }
        // Single quotes keep everything but themselves.
        let parts: Vec<String> = w.split('\'').map(|p| format!("'{p}'")).collect();
        parts.join("\"'\"")
    };
    words.iter().map(one).collect::<Vec<_>>().join(" ")
}

/// Opens `file` in `editor` (`core.editor`, see [`editor_argv`]) without waiting for it, or with
/// the OS default program when no editor is set.
pub fn open_in_editor(editor: Option<&str>, file: &Path) -> std::io::Result<()> {
    match editor.and_then(|e| editor_argv(e, file)) {
        Some(argv) => std::process::Command::new(&argv[0])
            .args(&argv[1..])
            .spawn()
            .map(|_| ()),
        None => open_with_os(file),
    }
}

/// Opens a file with the OS default program (not git, so not through `Runner`).
pub fn open_with_os(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new("explorer.exe");
        c.arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path);
        c
    };
    cmd.spawn().map(|_| ())
}

/// Shows a file selected in the OS file manager.
pub fn show_in_folder(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer.exe");
        // explorer reads `/select,"path"` as one raw argument.
        c.raw_arg(format!("/select,\"{}\"", path.display()));
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg("-R").arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(path.parent().unwrap_or(path));
        c
    };
    cmd.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::diff::PatchSource;
    use crate::git::patch::{Direction, FilePatch};
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn joined_words_split_back_into_the_same_ones() {
        for words in [
            &["npm", "test"][..],
            &[
                "a b",
                "",
                "it's",
                "\"q\"",
                "'\"'",
                "C:\\x y\\z",
                "&&",
                "$(x)",
                "{v}",
            ],
        ] {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            assert_eq!(command_words(&join_words(&words)), Some(words));
        }
    }

    #[test]
    fn editor_command_lines_become_argument_vectors() {
        let f = Path::new("a b.txt");
        let v = |c: &str| editor_argv(c, f);
        assert_eq!(v("code --wait").unwrap(), ["code", "--wait", "a b.txt"]);
        assert_eq!(
            v("'C:/Program Files/Ed/ed.exe' -n").unwrap(),
            ["C:/Program Files/Ed/ed.exe", "-n", "a b.txt"]
        );
        assert_eq!(
            v("\"my editor\"  --x=\"1 2\"").unwrap(),
            ["my editor", "--x=1 2", "a b.txt"]
        );
        assert_eq!(v("vim ''").unwrap(), ["vim", "", "a b.txt"]);
        assert!(v("").is_none());
        assert!(v("   ").is_none());
    }

    fn status_of<'a>(st: &'a crate::git::status::Status, path: &str) -> &'a FileEntry {
        st.files.iter().find(|f| f.path == path).expect(path)
    }

    #[test]
    fn reads_the_commit_template_git_names() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        assert_eq!(repo.commit_template().wait(), None);
        std::fs::write(dir.join("tpl.txt"), "Why:\n# hint\n").unwrap();
        git(dir, &["config", "commit.template", "tpl.txt"]);
        assert_eq!(
            repo.commit_template().wait().as_deref(),
            Some("Why:\n# hint\n")
        );
    }

    #[test]
    fn stages_and_unstages_single_lines_by_number() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        std::fs::write(dir.join("f.txt"), "a\nb\nc\nd\n").unwrap();
        repo.stage_all().wait().unwrap();
        repo.commit("first", CommitOptions::default()).unwrap();
        std::fs::write(dir.join("f.txt"), "A\nb\nc\nD\n").unwrap();
        // Line 1 only: its removal and its addition.
        assert_eq!(repo.stage_lines("f.txt", 1, 1, true).wait().unwrap(), 2);
        assert_eq!(git(dir, &["show", ":f.txt"]), "A\nb\nc\nd\n");
        assert_eq!(repo.stage_lines("f.txt", 2, 3, true).wait().unwrap(), 0);
        assert_eq!(repo.stage_lines("f.txt", 4, 4, true).wait().unwrap(), 2);
        assert_eq!(git(dir, &["show", ":f.txt"]), "A\nb\nc\nD\n");
        assert_eq!(repo.stage_lines("f.txt", 1, 1, false).wait().unwrap(), 2);
        assert_eq!(git(dir, &["show", ":f.txt"]), "a\nb\nc\nD\n");
        // The working tree is never touched.
        assert_eq!(
            std::fs::read_to_string(dir.join("f.txt")).unwrap(),
            "A\nb\nc\nD\n"
        );
    }

    #[test]
    fn stages_and_unstages_awkward_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        let names = ["a b.txt", "-dash.txt"];
        for n in names {
            std::fs::write(dir.join(n), "x\n").unwrap();
        }
        // Before the first commit.
        let paths: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        repo.stage(&paths).wait().unwrap();
        assert_eq!(repo.status().wait().unwrap().staged().count(), 2);
        repo.unstage(&paths[1..]).wait().unwrap();
        let st = repo.status().wait().unwrap();
        assert!(matches!(
            status_of(&st, "-dash.txt").state,
            FileState::Untracked
        ));
        repo.stage_all().wait().unwrap();
        repo.commit("first\n\nbody", CommitOptions::default())
            .unwrap();
        assert_eq!(repo.last_message().wait().unwrap(), "first\n\nbody");
        std::fs::remove_file(dir.join("a b.txt")).unwrap();
        repo.stage(&paths[..1]).wait().unwrap();
        let st = repo.status().wait().unwrap();
        assert!(status_of(&st, "a b.txt").is_staged(), "deletions stage too");
        repo.unstage_all().wait().unwrap();
        assert_eq!(repo.status().wait().unwrap().staged().count(), 0);
    }

    #[test]
    fn a_folder_stages_and_unstages_whole_but_never_its_conflicts() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        let put = |f: &str, text: &str| std::fs::write(dir.join(f), text).unwrap();
        // The second folder is what the first name would match as a pattern.
        std::fs::create_dir(dir.join("a[b]")).unwrap();
        std::fs::create_dir(dir.join("ab")).unwrap();
        put("a[b]/both.txt", "base\n");
        put("a[b]/gone.txt", "x\n");
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "base"]);
        git(dir, &["checkout", "-q", "-b", "other"]);
        put("a[b]/both.txt", "theirs\n");
        git(dir, &["commit", "-q", "-a", "-m", "theirs"]);
        git(dir, &["checkout", "-q", "main"]);
        put("a[b]/both.txt", "ours\n");
        git(dir, &["commit", "-q", "-a", "-m", "ours"]);
        let merge = repo.git.run_async(["merge", "other"], Mode::User).wait();
        assert!(merge.is_err(), "it conflicts");
        std::fs::remove_file(dir.join("a[b]/gone.txt")).unwrap();
        put("a[b]/new.txt", "n\n");
        put("ab/outside.txt", "o\n");

        let staged = || {
            let st = repo.status().wait().unwrap();
            let mut names: Vec<_> = st.staged().map(|f| f.path.clone()).collect();
            names.sort();
            names
        };
        repo.stage_folder("a[b]").wait().unwrap();
        assert_eq!(staged(), ["a[b]/gone.txt", "a[b]/new.txt"]);
        let st = repo.status().wait().unwrap();
        assert!(matches!(
            status_of(&st, "a[b]/both.txt").state,
            FileState::Conflicted { .. }
        ));
        git(dir, &["merge", "--abort"]);
        put("a[b]/new.txt", "n\n");
        put("ab/outside.txt", "o\n");
        git(dir, &["add", "-A"]);
        repo.unstage_folder("a[b]").wait().unwrap();
        assert_eq!(staged(), ["ab/outside.txt"]);
    }

    #[test]
    fn discards_every_kind_of_change() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        std::fs::write(dir.join("-t.txt"), "one\r\ntwo\r\n").unwrap();
        git(dir, &["add", "--", "-t.txt"]);
        git(dir, &["commit", "-q", "-m", "c"]);
        std::fs::write(dir.join("-t.txt"), "changed\r\n").unwrap();
        std::fs::write(dir.join("new file.txt"), "n\n").unwrap();
        std::fs::write(dir.join("added.txt"), "a\n").unwrap();
        git(dir, &["add", "added.txt"]);
        let st = repo.status().wait().unwrap();
        repo.discard(status_of(&st, "-t.txt"), false)
            .wait()
            .unwrap();
        repo.discard(status_of(&st, "new file.txt"), false)
            .wait()
            .unwrap();
        repo.discard(status_of(&st, "added.txt"), true)
            .wait()
            .unwrap();
        assert!(repo.status().wait().unwrap().files.is_empty());
        assert_eq!(
            std::fs::read(dir.join("-t.txt")).unwrap(),
            b"one\r\ntwo\r\n"
        );
        assert!(!dir.join("added.txt").exists());

        std::fs::write(dir.join("-t.txt"), "staged\r\n").unwrap();
        git(dir, &["add", "--", "-t.txt"]);
        let st = repo.status().wait().unwrap();
        repo.discard(status_of(&st, "-t.txt"), true).wait().unwrap();
        assert!(repo.status().wait().unwrap().files.is_empty());
    }

    #[test]
    fn applies_hunks_and_lines_to_a_crlf_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        let base: String = (1..=12).map(|i| format!("line {i}\r\n")).collect();
        std::fs::write(dir.join("c r.txt"), &base).unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "c"]);
        let changed = base
            .replace("line 2\r\n", "LINE 2\r\n")
            .replace("line 11\r\n", "line 11\r\nextra\r\n");
        std::fs::write(dir.join("c r.txt"), &changed).unwrap();

        let unstaged = PatchSource::Unstaged {
            path: "c r.txt".into(),
        };
        let p = FilePatch::parse(&repo.patch(&unstaged).wait().unwrap()).unwrap();
        assert_eq!(p.hunks.len(), 2);
        repo.apply(&p.hunk_patch(1).unwrap(), ApplyTo::Index)
            .wait()
            .unwrap();
        let index = git(dir, &["show", ":c r.txt"]);
        assert!(index.contains("line 11\r\nextra\r\n"), "{index:?}");
        assert!(index.contains("line 2\r\n"), "first hunk not staged");

        // Unstage it again, then stage only the added `LINE 2`.
        let staged = PatchSource::Staged {
            path: "c r.txt".into(),
        };
        let s = FilePatch::parse(&repo.patch(&staged).wait().unwrap()).unwrap();
        repo.apply(&s.hunk_patch(0).unwrap(), ApplyTo::IndexReverse)
            .wait()
            .unwrap();
        assert_eq!(git(dir, &["show", ":c r.txt"]), base);
        let p = FilePatch::parse(&repo.patch(&unstaged).wait().unwrap()).unwrap();
        let plus = p.hunks[0]
            .lines
            .iter()
            .position(|l| l.text.starts_with("LINE 2"))
            .unwrap();
        let patch = p.select(&[(0, plus)], Direction::Forward).unwrap();
        repo.apply(&patch, ApplyTo::Index).wait().unwrap();
        let index = git(dir, &["show", ":c r.txt"]);
        assert!(index.contains("line 2\r\nLINE 2\r\nline 3"), "{index:?}");

        // Discard the second hunk from the working tree.
        let p = FilePatch::parse(&repo.patch(&unstaged).wait().unwrap()).unwrap();
        let last = p.hunks.len() - 1;
        repo.apply(&p.hunk_patch(last).unwrap(), ApplyTo::WorktreeReverse)
            .wait()
            .unwrap();
        let work = std::fs::read_to_string(dir.join("c r.txt")).unwrap();
        assert!(!work.contains("extra"));
        assert!(work.contains("LINE 2\r\n"));
    }

    #[test]
    fn commits_amends_skips_hooks_and_pushes() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("work");
        let remote = tmp.path().join("remote.git");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        git(tmp.path(), &["init", "-q", "--bare", "remote.git"]);
        let repo = user_repo(&dir);
        std::fs::write(dir.join("f"), "1\n").unwrap();
        repo.stage_all().wait().unwrap();
        let msg = "it's \"quoted\" $HOME `x`\n\n-- not an option";
        repo.commit(msg, CommitOptions::default()).unwrap();
        assert_eq!(repo.last_message().wait().unwrap(), msg);
        repo.commit(
            "amended",
            CommitOptions {
                amend: true,
                skip_hooks: false,
            },
        )
        .unwrap();
        assert_eq!(git(&dir, &["rev-list", "--count", "HEAD"]).trim(), "1");

        // A failing pre-commit hook blocks a commit unless hooks are skipped.
        let hooks = tmp.path().join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        git(&dir, &["config", "core.hooksPath", hooks.to_str().unwrap()]);
        std::fs::write(hooks.join("pre-commit"), "#!/bin/sh\nexit 1\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(
                hooks.join("pre-commit"),
                std::fs::Permissions::from_mode(0o755),
            )
            .unwrap();
        }
        std::fs::write(dir.join("f"), "2\n").unwrap();
        repo.stage_all().wait().unwrap();
        assert!(repo.commit("blocked", CommitOptions::default()).is_err());
        repo.commit(
            "skipped",
            CommitOptions {
                amend: false,
                skip_hooks: true,
            },
        )
        .unwrap();

        assert!(
            repo.push_branch(false, false, &Default::default()).is_err(),
            "no remote yet"
        );
        git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
        repo.push_branch(false, false, &Default::default()).unwrap();
        assert_eq!(
            git(&remote, &["log", "-1", "--format=%s", "main"]).trim(),
            "skipped"
        );
        std::fs::remove_file(hooks.join("pre-commit")).unwrap();
        std::fs::write(dir.join("f"), "3\n").unwrap();
        repo.stage_all().wait().unwrap();
        repo.commit("third", CommitOptions::default()).unwrap();
        repo.push_branch(true, false, &Default::default()).unwrap();
        assert_eq!(
            git(&remote, &["log", "-1", "--format=%s", "main"]).trim(),
            "third"
        );
    }

    #[test]
    fn gitignore_choices_and_markers() {
        let c = ignore_choices("src/a b/x[1].rs");
        assert_eq!(
            c,
            vec![
                (IgnoreKind::File, "/src/a b/x\\[1].rs".to_string()),
                (IgnoreKind::Folder, "/src/a b/".to_string()),
                (IgnoreKind::Extension, "*.rs".to_string()),
            ]
        );
        assert_eq!(
            ignore_choices(".env"),
            vec![(IgnoreKind::File, "/.env".to_string())]
        );
        assert_eq!(ignore_choices("#x")[0].1, "/#x");
        assert_eq!(append_ignore("a", "b"), "a\nb\n");
        assert_eq!(append_ignore("a\r\nb\r\n", "b"), "a\r\nb\r\n");
        assert_eq!(append_ignore("", "/c"), "/c\n");
        assert!(has_conflict_markers(
            "x\n<<<<<<< HEAD\na\n=======\nb\n>>>>>>> o\n"
        ));
        assert!(has_conflict_markers("=======\r\n"));
        assert!(!has_conflict_markers("a <<<<<<< b\n========\n"));
    }

    #[test]
    fn adds_to_gitignore_in_the_work_tree() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let repo = user_repo(tmp.path());
        repo.add_to_gitignore("*.log").unwrap();
        repo.add_to_gitignore("*.log").unwrap();
        assert_eq!(
            std::fs::read_to_string(tmp.path().join(".gitignore")).unwrap(),
            "*.log\n"
        );
    }

    /// Why hunk and line staging is off while whitespace is hidden: the hidden patch is not the
    /// change. Staging its hunk would leave the re-indented lines unstaged, and the full patch
    /// still stages everything.
    #[test]
    fn a_whitespace_hidden_patch_is_not_the_change() {
        use crate::git::diff::Whitespace;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let repo = user_repo(dir);
        std::fs::write(dir.join("f.txt"), "fn a() {\nx\n}\nkeep\n").unwrap();
        git(dir, &["add", "f.txt"]);
        git(dir, &["commit", "-qm", "one"]);
        std::fs::write(dir.join("f.txt"), "fn a() {\n    x\n}\nkeep\nnew\n").unwrap();
        let src = PatchSource::Unstaged {
            path: "f.txt".into(),
        };
        let ws = Whitespace {
            all: true,
            ..Default::default()
        };
        let hidden =
            FilePatch::parse(&repo.patch_with_context(&src, None, ws).wait().unwrap()).unwrap();
        let full = FilePatch::parse(&repo.patch(&src).wait().unwrap()).unwrap();
        let changes = |p: &FilePatch| {
            p.hunks
                .iter()
                .flat_map(|h| &h.lines)
                .filter(|l| l.is_change())
                .count()
        };
        // The re-indented line is missing from the hidden patch.
        assert_eq!(changes(&hidden), 1);
        assert_eq!(changes(&full), 3);
        // Staging every hunk of the full patch stages the whole change.
        for i in 0..full.hunks.len() {
            repo.apply(&full.hunk_patch(i).unwrap(), ApplyTo::Index)
                .wait()
                .unwrap();
        }
        assert_eq!(git(dir, &["diff", "--name-only"]).trim(), "");
        let _ = Direction::Forward;
    }
}
