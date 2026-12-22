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

/// The user's line endings are kept as they are, both ways.
const AS_IS: [&str; 2] = ["-c", "core.autocrlf=false"];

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
        path: &str,
        parent: Option<&str>,
    ) -> Result<String, GitError> {
        let tree = line(git, vec!["write-tree".into()]).await?;
        let mut args = vec!["commit-tree".into(), "--no-gpg-sign".into()];
        if let Some(p) = parent {
            args.extend(["-p".into(), p.into()]);
        }
        args.extend(["-m".into(), path.into(), tree]);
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
        let index = OwnIndex::new();
        let git = self.with_index(&index.0);
        line(
            &git,
            vec![
                "update-index".into(),
                "--add".into(),
                "--cacheinfo".into(),
                format!("{mode},{id},{path}"),
            ],
        )
        .await?;
        self.commit_index(&git, path, None).await.map(Some)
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
        let here = std::fs::symlink_metadata(self.root.join(path)).is_ok_and(|m| !m.is_dir());
        let id = if here {
            let index = OwnIndex::new();
            let git = self.with_index(&index.0);
            let [c, as_is] = AS_IS;
            let add = [c, as_is, "add", "-f", "--sparse", "--", &exactly(path)];
            line(&git, add.map(String::from).to_vec()).await?;
            self.commit_index(&git, path, parent.as_deref()).await?
        } else {
            match parent {
                Some(p) => p,
                None => return Ok(None),
            }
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
        let args = ["ls-tree", "-r", "--name-only", "-z", id];
        let out = self.git.run_async(args, Mode::Background).await?;
        for path in String::from_utf8_lossy(&out)
            .split('\0')
            .filter(|p| !p.is_empty())
        {
            self.save_file(path, has_staged).await?;
            let mut from = vec![(id, "--worktree")];
            if has_staged {
                from.push((&staged, "--staged"));
            }
            for (source, to) in from {
                let source = format!("--source={source}");
                let [c, as_is] = AS_IS;
                let args = [c, as_is, "restore", &source, to, "--", &exactly(path)];
                line(&self.git, args.map(String::from).to_vec()).await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};
    use crate::git::timeline::PutBack;

    fn discard(repo: &Repo, path: &str, staged: bool) {
        let st = repo.status().wait().unwrap();
        let f = st.files.iter().find(|f| f.path == path).unwrap().clone();
        repo.discard(&f, staged).wait().unwrap();
    }

    fn newest(repo: &Repo) -> PutBack {
        let all = repo.timeline(&[]).wait().unwrap();
        all.into_iter()
            .filter_map(|m| m.put_back)
            .find(|p| matches!(p, PutBack::File { .. }))
            .expect("a discarded file in the timeline")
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
        discard(&repo, "a [1]/t.txt", false);
        assert_eq!(read("a [1]/t.txt"), "one\n");
        let p = newest(&repo);
        assert!(matches!(&p, PutBack::File { path, .. } if path == "a [1]/t.txt"));
        repo.put_back(&p).wait().unwrap();
        assert_eq!(read("a [1]/t.txt"), "edited\n");
        assert_eq!(git(dir, &["diff", "--cached", "--name-only"]), "");
        git(dir, &["restore", "."]);

        // A file git never had.
        git(dir, &["config", "core.autocrlf", "true"]);
        write("new file.txt", "mine\n");
        discard(&repo, "new file.txt", false);
        assert!(!dir.join("new file.txt").exists());
        repo.put_back(&newest(&repo)).wait().unwrap();
        assert_eq!(read("new file.txt"), "mine\n", "its line endings kept");
        git(dir, &["config", "core.autocrlf", "false"]);
        assert_eq!(git(dir, &["diff", "--cached", "--name-only"]), "");
        std::fs::remove_file(dir.join("new file.txt")).unwrap();

        // Staged one way and edited further: both come back, each in its place.
        write("a [1]/t.txt", "staged\n");
        git(dir, &["add", "."]);
        write("a [1]/t.txt", "and more\n");
        discard(&repo, "a [1]/t.txt", true);
        assert_eq!(read("a [1]/t.txt"), "one\n");
        repo.put_back(&newest(&repo)).wait().unwrap();
        assert_eq!(read("a [1]/t.txt"), "and more\n");
        assert_eq!(git(dir, &["show", ":a [1]/t.txt"]), "staged\n");
        // Never a branch or a commit of the user's.
        assert_eq!(git(dir, &["rev-list", "--count", "--branches"]).trim(), "1");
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
        discard(&repo, "t", false);
        assert_eq!(files(), 0, "a deleted file loses nothing");

        std::fs::write(dir.join("t"), "first\n").unwrap();
        discard(&repo, "t", false);
        let first = newest(&repo);
        std::fs::write(dir.join("t"), "second\n").unwrap();
        repo.put_back(&first).wait().unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("t")).unwrap(), "first\n");
        assert_eq!(files(), 2, "the second version was saved too");
    }
}
