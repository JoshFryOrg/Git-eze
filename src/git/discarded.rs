//! Keeping what Discard throws away. The file as it was becomes a commit nothing points at but
//! a backup ref (`refs/git-eze/backup/<time>-discard/files/<id>`), built in an index of its own so
//! the user's staging area is never touched. Its parent, when there is one, holds the staged
//! version. Listed in the timeline and kept 30 days like every other backup.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use super::repo::Repo;
use super::runner::Runner;
use super::{GitError, Mode};
use crate::app::file_edit::{self, Refusal};

/// The action named in the backup ref.
pub const ACTION: &str = "discard";
/// What a saved file's backup is filed under (`<what>` in the ref's name).
pub const FILES: &str = "files/";

/// An index file of our own, removed when done. In a folder of its own, as git also writes
/// `<index>.lock` beside it, and that has failed in a crowded temporary folder.
pub(super) struct OwnIndex(PathBuf);

impl OwnIndex {
    pub(super) fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let name = format!("git-eze-index-{}-{n}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        // One left by a crashed run with this process id would add its files.
        let _ = std::fs::remove_dir_all(&dir);
        // If it can't be made, git says so when it writes the index.
        let _ = std::fs::create_dir_all(&dir);
        Self(dir.join("index"))
    }

    pub(super) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for OwnIndex {
    fn drop(&mut self) {
        if let Some(dir) = self.0.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The rest of the message on a commit holding a file's own bytes. One without it holds what git
/// stores (a link, or a file only its staged version was left of), so git writes it back.
const OWN_BYTES: &str = "the bytes on disk";

/// The file mode git gives a symbolic link.
const LINK: &str = "120000";

/// The mode git gives the file `meta` describes.
fn mode_of(meta: &std::fs::Metadata) -> &'static str {
    #[cfg(unix)]
    let executable = std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o100 != 0;
    #[cfg(not(unix))]
    let executable = false;
    match executable {
        _ if meta.is_symlink() => LINK,
        true => "100755",
        false => "100644",
    }
}

/// `path` and nothing else, whatever characters it has.
fn exactly(path: &str) -> String {
    format!(":(top,literal){path}")
}

async fn line(git: &Runner, args: Vec<String>) -> Result<String, GitError> {
    let out = git.run_async(args, Mode::User).await?;
    Ok(String::from_utf8_lossy(&out).trim().to_string())
}

impl Repo {
    /// This repository's git, writing trees from `index` and commits under the app's own name
    /// (the user may have set none, and these are not their commits).
    fn with_index(&self, index: &Path) -> Runner {
        let mut git = self.git.clone();
        let mut set = |k: &str, v: OsString| git.env.push((k.into(), v));
        set("GIT_INDEX_FILE", index.into());
        for who in ["AUTHOR", "COMMITTER"] {
            set(&format!("GIT_{who}_NAME"), "Git-eze".into());
            set(&format!("GIT_{who}_EMAIL"), "git-eze@localhost".into());
        }
        git
    }

    async fn commit_index(
        &self,
        git: &Runner,
        message: &[&str],
        parent: Option<&str>,
    ) -> Result<String, GitError> {
        let tree = line(git, vec!["write-tree".into()]).await?;
        let mut args = vec!["commit-tree".into(), "--no-gpg-sign".into()];
        if let Some(p) = parent {
            args.extend(["-p".into(), p.into()]);
        }
        for part in message {
            args.extend(["-m".into(), part.to_string()]);
        }
        args.push(tree);
        line(git, args).await
    }

    /// The staged version of `path` as a commit, or `None` when it is not in the index.
    async fn save_staged(&self, path: &str) -> Result<Option<String>, GitError> {
        let args = ["ls-files", "-s", "-z", "--", &exactly(path)];
        let out = self.git.run_async(args, Mode::Background).await?;
        let out = String::from_utf8_lossy(&out);
        // `<mode> <id> <stage>\t<path>`; anything but stage 0 is a conflict, never discarded.
        let entry = out
            .split('\0')
            .filter_map(|e| e.split_once('\t'))
            .find(|(meta, name)| *name == path && meta.ends_with(" 0"));
        let Some((meta, _)) = entry else {
            return Ok(None);
        };
        let mut meta = meta.split(' ');
        let (mode, id) = (meta.next().unwrap_or(""), meta.next().unwrap_or(""));
        self.commit_blob((mode, id), path, &[path], None)
            .await
            .map(Some)
    }

    /// A commit holding only `path`, with the content `id`.
    async fn commit_blob(
        &self,
        (mode, id): (&str, &str),
        path: &str,
        message: &[&str],
        parent: Option<&str>,
    ) -> Result<String, GitError> {
        let index = OwnIndex::new();
        let git = self.with_index(&index.0);
        let entry = format!("{mode},{id},{path}");
        let add = ["update-index", "--add", "--cacheinfo", &entry];
        line(&git, add.map(String::from).to_vec()).await?;
        self.commit_index(&git, message, parent).await
    }

    /// `path` as it is on disk, as a commit. A file's own bytes: `git add` would pass them
    /// through its line endings and filters, which do not always give the same bytes back.
    async fn save_on_disk(
        &self,
        path: &str,
        mode: &str,
        parent: Option<&str>,
    ) -> Result<String, GitError> {
        if mode == LINK {
            let index = OwnIndex::new();
            let git = self.with_index(&index.0);
            let add = ["add", "-f", "--sparse", "--", &exactly(path)];
            line(&git, add.map(String::from).to_vec()).await?;
            return self.commit_index(&git, &[path], parent).await;
        }
        let hash = ["hash-object", "-w", "--no-filters", "--", path];
        let id = line(&self.git, hash.map(String::from).to_vec()).await?;
        self.commit_blob((mode, &id), path, &[path, OWN_BYTES], parent)
            .await
    }

    /// Saves `path` as it is on disk (and, with `staged`, as it is staged) before it is thrown
    /// away. `None` when there is nothing of the user's to lose: the file is not there, or it is
    /// a folder (a submodule), which Discard leaves alone. Returns the saved commit.
    pub async fn save_file(&self, path: &str, staged: bool) -> Result<Option<String>, GitError> {
        if self.git.dry_run {
            return Ok(None);
        }
        let parent = match staged {
            true => self.save_staged(path).await?,
            false => None,
        };
        let here = std::fs::symlink_metadata(self.root.join(path)).ok();
        let id = match (here.filter(|m| !m.is_dir()), parent) {
            (Some(meta), parent) => {
                self.save_on_disk(path, mode_of(&meta), parent.as_deref())
                    .await?
            }
            (None, Some(parent)) => parent,
            (None, None) => return Ok(None),
        };
        let what = format!("{FILES}{id}");
        self.backup(ACTION, &id, &what).await?;
        Ok(Some(id))
    }

    /// Puts back a file saved by [`Repo::save_file`]. What is there now is saved first.
    pub async fn put_file_back(&self, id: &str) -> Result<(), GitError> {
        let staged = format!("{id}^");
        let has_staged = self
            .git
            .run_async(
                ["rev-parse", "--verify", "--quiet", &staged],
                Mode::Background,
            )
            .await
            .is_ok();
        let args = ["cat-file", "commit", id];
        let saved = self.git.run_async(args, Mode::Background).await?;
        let own_bytes = String::from_utf8_lossy(&saved)
            .trim_end()
            .ends_with(&format!("\n\n{OWN_BYTES}"));
        let args = ["ls-tree", "-r", "-z", id];
        let out = self.git.run_async(args, Mode::Background).await?;
        let out = String::from_utf8_lossy(&out);
        // `<mode> blob <id>\t<path>`
        for (meta, path) in out.split('\0').filter_map(|e| e.split_once('\t')) {
            self.save_file(path, has_staged).await?;
            match (meta.split(' ').next(), meta.rsplit(' ').next()) {
                (Some(mode), Some(blob)) if own_bytes => {
                    self.write_back(path, blob, mode == "100755").await?;
                }
                _ => self.restore(id, "--worktree", path).await?,
            }
            if has_staged {
                self.restore(&staged, "--staged", path).await?;
            }
        }
        Ok(())
    }

    async fn restore(&self, source: &str, to: &str, path: &str) -> Result<(), GitError> {
        let source = format!("--source={source}");
        let args = ["restore", &source, to, "--", &exactly(path)];
        line(&self.git, args.map(String::from).to_vec())
            .await
            .map(|_| ())
    }

    /// Writes the saved bytes themselves: `git restore` would pass them through filters.
    async fn write_back(&self, path: &str, blob: &str, exe: bool) -> Result<(), GitError> {
        let args = ["cat-file", "blob", blob];
        let bytes = self.git.run_async(args, Mode::Background).await?;
        let (root, rel) = (self.root.clone(), path.to_string());
        crate::offload::unblock(move || file_edit::put_bytes(&root, &rel, &bytes, exe))
            .await
            .map_err(|e| {
                let why = match e {
                    Refusal::Io(why) => why,
                    _ => "a link or a file is where its folder was".into(),
                };
                GitError::Other(format!("could not put {path} back: {why}"))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};
    use crate::git::timeline::PutBack;

    /// Discards `path` and gives its own entry in the timeline. Not the newest one: backups
    /// made in the same second have no order among them.
    fn discard(repo: &Repo, path: &str, staged: bool) -> Option<PutBack> {
        let st = repo.status().wait().unwrap();
        let f = st.files.iter().find(|f| f.path == path).unwrap().clone();
        let saved = repo.discard(&f, staged).wait().unwrap()?;
        let all = repo.timeline(&[]).wait().unwrap();
        let mine = |p: &PutBack| matches!(p, PutBack::File { id, .. } if *id == saved);
        let found = all.into_iter().filter_map(|m| m.put_back).find(mine);
        Some(found.expect("the discarded file in the timeline"))
    }

    #[test]
    fn a_discarded_file_comes_back_from_the_timeline() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let write = |p: &str, t: &str| std::fs::write(dir.join(p), t).unwrap();
        let read = |p: &str| std::fs::read_to_string(dir.join(p)).unwrap();
        std::fs::create_dir(dir.join("a [1]")).unwrap();
        write("a [1]/t.txt", "one\n");
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "one"]);
        let repo = user_repo(dir);

        // A tracked file's edits, in a folder whose name is a pattern.
        write("a [1]/t.txt", "edited\n");
        let saved = discard(&repo, "a [1]/t.txt", false).unwrap();
        assert_eq!(read("a [1]/t.txt"), "one\n");
        assert!(matches!(&saved, PutBack::File { path, .. } if path == "a [1]/t.txt"));
        repo.put_back(&saved).wait().unwrap();
        assert_eq!(read("a [1]/t.txt"), "edited\n");
        assert_eq!(git(dir, &["diff", "--cached", "--name-only"]), "");
        git(dir, &["restore", "."]);

        // A file git never had.
        git(dir, &["config", "core.autocrlf", "true"]);
        write("new file.txt", "mine\n");
        let saved = discard(&repo, "new file.txt", false).unwrap();
        assert!(!dir.join("new file.txt").exists());
        repo.put_back(&saved).wait().unwrap();
        assert_eq!(read("new file.txt"), "mine\n", "its line endings kept");
        git(dir, &["config", "core.autocrlf", "false"]);
        assert_eq!(git(dir, &["diff", "--cached", "--name-only"]), "");
        std::fs::remove_file(dir.join("new file.txt")).unwrap();

        // Staged one way and edited further: both come back, each in its place.
        write("a [1]/t.txt", "staged\n");
        git(dir, &["add", "."]);
        write("a [1]/t.txt", "and more\n");
        let saved = discard(&repo, "a [1]/t.txt", true).unwrap();
        assert_eq!(read("a [1]/t.txt"), "one\n");
        repo.put_back(&saved).wait().unwrap();
        assert_eq!(read("a [1]/t.txt"), "and more\n");
        assert_eq!(git(dir, &["show", ":a [1]/t.txt"]), "staged\n");
        // Never a branch or a commit of the user's.
        assert_eq!(git(dir, &["rev-list", "--count", "--branches"]).trim(), "1");
    }

    #[test]
    fn a_discarded_file_comes_back_byte_for_byte_whatever_git_does_to_it() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let rules = "*.lf text eol=lf\n*.crlf text eol=crlf\n*.up filter=up\n*.id ident\n";
        std::fs::write(dir.join(".gitattributes"), rules).unwrap();
        git(dir, &["config", "filter.up.clean", "tr a-z A-Z"]);
        git(dir, &["config", "filter.up.smudge", "tr a-z A-Z"]);
        let names = ["t.lf", "t.crlf", "t.up", "t.id"];
        for name in names {
            std::fs::write(dir.join(name), "one\n").unwrap();
        }
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "one"]);
        let repo = user_repo(dir);
        let mixed = b"edited\r\nmixed\n$Id: mine $\r\n\xFF";
        let new = names.map(|n| format!("new.{n}"));
        for name in names.into_iter().chain(new.iter().map(String::as_str)) {
            let file = dir.join(name);
            std::fs::write(&file, mixed).unwrap();
            let saved = discard(&repo, name, false).unwrap();
            assert_ne!(std::fs::read(&file).ok().as_deref(), Some(&mixed[..]));
            repo.put_back(&saved).wait().unwrap();
            assert_eq!(std::fs::read(&file).unwrap(), mixed, "{name}");
        }
        assert_eq!(git(dir, &["diff", "--cached", "--name-only"]), "");

        // Staged, then deleted: only what git stored is left, so git writes it out.
        git(dir, &["restore", "."]);
        std::fs::write(dir.join("t.crlf"), "staged\n").unwrap();
        git(dir, &["add", "t.crlf"]);
        std::fs::remove_file(dir.join("t.crlf")).unwrap();
        let saved = discard(&repo, "t.crlf", true).unwrap();
        repo.put_back(&saved).wait().unwrap();
        assert_eq!(std::fs::read(dir.join("t.crlf")).unwrap(), b"staged\r\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_and_a_program_come_back_as_they_were() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
        let repo = user_repo(dir);
        symlink("nowhere", dir.join("link")).unwrap();
        let saved = discard(&repo, "link", false).unwrap();
        assert!(dir.join("link").symlink_metadata().is_err());
        repo.put_back(&saved).wait().unwrap();
        let to = std::fs::read_link(dir.join("link")).unwrap();
        assert_eq!(to, Path::new("nowhere"));

        let run = dir.join("run");
        std::fs::write(&run, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
        let saved = discard(&repo, "run", false).unwrap();
        assert!(!run.exists());
        repo.put_back(&saved).wait().unwrap();
        let mode = std::fs::metadata(&run).unwrap().permissions().mode();
        assert_eq!(mode & 0o100, 0o100);
    }

    #[test]
    fn putting_back_saves_what_it_replaces_and_a_deletion_saves_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        std::fs::write(dir.join("t"), "one\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-q", "-m", "one"]);
        let repo = user_repo(dir);
        let files = || {
            let all = repo.backups().wait().unwrap();
            all.iter().filter(|b| b.what.starts_with(FILES)).count()
        };
        std::fs::remove_file(dir.join("t")).unwrap();
        assert!(discard(&repo, "t", false).is_none());
        assert_eq!(files(), 0, "a deleted file loses nothing");

        std::fs::write(dir.join("t"), "first\n").unwrap();
        let first = discard(&repo, "t", false).unwrap();
        std::fs::write(dir.join("t"), "second\n").unwrap();
        repo.put_back(&first).wait().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("t")).unwrap(), "first\n");
        assert_eq!(files(), 2, "the second version was saved too");
    }
}
