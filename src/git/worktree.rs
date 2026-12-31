//! Linked worktrees: `git worktree list --porcelain -z`, and add / remove / lock / unlock / prune.
//! Reads are `Mode::Background`; every change is `Mode::User` through the user's git.

use std::path::{Path, PathBuf};

use super::repo::Repo;
use super::status::{FileEntry, FileState, Status};
use super::{GitError, Mode};

pub const LIST_ARGS: [&str; 4] = ["worktree", "list", "--porcelain", "-z"];

/// One worktree of the repository, the main one first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Worktree {
    pub path: PathBuf,
    /// The commit checked out (`None` in a bare repository's own entry).
    pub head: Option<String>,
    /// The branch checked out, without `refs/heads/` (`None` when detached or bare).
    pub branch: Option<String>,
    pub bare: bool,
    pub detached: bool,
    /// Locked, with the reason given (may be empty).
    pub locked: Option<String>,
    /// Git can prune it (its folder is gone), with git's reason.
    pub prunable: Option<String>,
}

impl Worktree {
    /// The folder's last name, shown in the left panel.
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.path.display().to_string())
    }
}

/// Whether `w` is the repository's main folder: git always lists it first.
pub fn is_main(list: &[Worktree], w: &Worktree) -> bool {
    list.first().is_some_and(|m| m.path == w.path)
}

/// Parses `git worktree list --porcelain -z`: attribute lines end in NUL, a record in an extra NUL.
pub fn parse(out: &[u8]) -> Result<Vec<Worktree>, GitError> {
    let text = String::from_utf8_lossy(out);
    let mut list = Vec::new();
    let mut cur: Option<Worktree> = None;
    for field in text.split('\0') {
        if field.is_empty() {
            if let Some(w) = cur.take() {
                list.push(w);
            }
            continue;
        }
        let (key, value) = field.split_once(' ').unwrap_or((field, ""));
        if key == "worktree" {
            if let Some(w) = cur.take() {
                list.push(w);
            }
            cur = Some(Worktree {
                path: PathBuf::from(value),
                ..Default::default()
            });
            continue;
        }
        let Some(w) = cur.as_mut() else {
            return Err(GitError::Parse {
                what: "worktree list",
                detail: format!("{field:?} before any worktree"),
            });
        };
        match key {
            "HEAD" => w.head = Some(value.to_string()),
            "branch" => w.branch = Some(value.strip_prefix("refs/heads/").unwrap_or(value).into()),
            "bare" => w.bare = true,
            "detached" => w.detached = true,
            "locked" => w.locked = Some(value.to_string()),
            "prunable" => w.prunable = Some(value.to_string()),
            _ => {} // Newer git may add attributes; they are not needed here.
        }
    }
    if let Some(w) = cur.take() {
        list.push(w);
    }
    Ok(list)
}

/// The worktree other than `here` that has `branch` checked out, if any.
pub fn held_elsewhere<'a>(list: &'a [Worktree], branch: &str, here: &Path) -> Option<&'a Worktree> {
    list.iter()
        .find(|w| w.branch.as_deref() == Some(branch) && !same_path(&w.path, here))
}

/// A linked worktree (made by `git worktree add`), not a main checkout or a submodule.
pub fn is_linked(root: &Path) -> bool {
    main_folder(root).is_some()
}

/// The main folder of the repository `root` is a linked worktree of (a bare repository's own
/// folder); `None` when it is not one. A worktree's `.git` is a file pointing at the main
/// repository's `worktrees/<name>`; a submodule's points at `modules/<name>` instead.
pub fn main_folder(root: &Path) -> Option<PathBuf> {
    let file = root.join(".git");
    if !file.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(file).ok()?;
    let own = root.join(text.strip_prefix("gitdir:")?.trim());
    let worktrees = own.parent().filter(|p| p.ends_with("worktrees"))?;
    let common = worktrees.parent()?;
    let main = match common.ends_with(".git") {
        true => common.parent()?,
        false => common,
    };
    Some(plain(main))
}

/// `path` with its `..` steps worked out, by its text alone.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            std::path::Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// Compares two folder paths as git and the OS print them (slashes and, on Windows, case differ).
pub fn same_path(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    // The same folder can be spelled two ways when a link is on the path (macOS's /var is
    // /private/var, and git reports the resolved form): compare the resolved paths too.
    norm(a) == norm(b)
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(x), Ok(y)) if norm(&x) == norm(&y)
        )
}

/// What a new worktree checks out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Start {
    /// An existing local branch not checked out anywhere.
    Branch(String),
    /// A new branch made at a revision.
    NewBranch { name: String, at: String },
}

pub fn add_args(path: &Path, start: &Start) -> Vec<String> {
    let mut a = vec!["worktree".to_string(), "add".to_string()];
    match start {
        Start::Branch(b) => {
            a.extend([
                "--end-of-options".into(),
                path.to_string_lossy().into(),
                b.clone(),
            ]);
        }
        Start::NewBranch { name, at } => {
            a.extend([
                "-b".into(),
                name.clone(),
                "--end-of-options".into(),
                path.to_string_lossy().into(),
                at.clone(),
            ]);
        }
    }
    a
}

/// Whether git refused because the branch is checked out in another worktree (`LC_ALL=C`).
pub fn is_held_error(e: &GitError) -> bool {
    matches!(e, GitError::Failed { stderr, .. }
        if stderr.contains("is already used by worktree") || stderr.contains("is already checked out at"))
}

/// Whether `worktree remove` refused because of changes (force needed).
pub fn is_dirty_error(e: &GitError) -> bool {
    matches!(e, GitError::Failed { stderr, .. }
        if stderr.contains("contains modified or untracked files") || stderr.contains("use --force"))
}

/// The linked worktrees inside `root`, as paths relative to it with `/`.
fn nested(list: &[Worktree], root: &Path) -> Vec<String> {
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/");
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let top = format!("{}/", norm(&root).trim_end_matches('/'));
    list.iter()
        .filter_map(|w| {
            let p = norm(&std::fs::canonicalize(&w.path).ok()?);
            Some(p.strip_prefix(&top)?.trim_end_matches('/').to_string())
        })
        .collect()
}

impl Repo {
    /// Drops this repository's own worktrees from a status: git lists one kept inside the work
    /// tree as an untracked folder, and it is never a change (maintainer, 2026-12-22). Untracked
    /// files are listed singly, so only a nested repository's path ends in `/`: the worktree list
    /// is read only then.
    pub(super) async fn without_worktrees(&self, st: &mut Status) -> Result<(), GitError> {
        let folder = |f: &FileEntry| f.state == FileState::Untracked && f.path.ends_with('/');
        if st.files.iter().any(folder) {
            let ours = nested(&self.worktrees().await?, &self.root);
            st.files
                .retain(|f| !(folder(f) && ours.iter().any(|w| w == f.path.trim_end_matches('/'))));
        }
        Ok(())
    }

    /// Pathspecs that keep `git add` out of the worktrees inside this one: adding one would
    /// record it as a broken submodule.
    pub(super) async fn worktree_excludes(&self) -> Result<Vec<String>, GitError> {
        Ok(nested(&self.worktrees().await?, &self.root)
            .into_iter()
            .map(|p| format!(":(top,exclude,literal){p}"))
            .collect())
    }

    pub async fn worktrees(&self) -> Result<Vec<Worktree>, GitError> {
        parse(&self.git.run_async(LIST_ARGS, Mode::Background).await?)
    }

    /// How many files differ in another worktree (`status` run there, `Mode::Background`).
    pub async fn worktree_changes(&self, path: &Path) -> Result<usize, GitError> {
        let mut there = self.clone();
        there.git.dir = path.to_path_buf();
        there.root = path.to_path_buf();
        Ok(there.status().await?.files.len())
    }

    pub async fn add_worktree(&self, path: &Path, start: &Start) -> Result<(), GitError> {
        self.git
            .run_async(add_args(path, start), Mode::User)
            .await
            .map(|_| ())
    }

    /// Why the worktree at `path` may not be removed: the main one holds the repository, and
    /// the one open here is in use. `None` when it may.
    pub async fn remove_refusal(&self, path: &Path) -> Result<Option<String>, GitError> {
        let list = self.worktrees().await?;
        if list.first().is_some_and(|m| same_path(&m.path, path)) {
            return Ok(Some(
                "this is the main worktree, which holds the repository; it cannot be removed"
                    .into(),
            ));
        }
        if same_path(&self.root, path) {
            return Ok(Some(
                "this worktree is the one open here; open another one first".into(),
            ));
        }
        Ok(None)
    }

    /// Removes a worktree's folder; the branch stays. `force` also drops its changes. Refuses
    /// the main worktree and the one open here ([`Repo::remove_refusal`]).
    pub async fn remove_worktree(&self, path: &Path, force: bool) -> Result<(), GitError> {
        if let Some(why) = self.remove_refusal(path).await? {
            return Err(GitError::Other(why));
        }
        let mut a = vec!["worktree".into(), "remove".into()];
        if force {
            a.push("--force".to_string());
        }
        a.extend([
            "--end-of-options".into(),
            path.to_string_lossy().into_owned(),
        ]);
        self.git.run_async(a, Mode::User).await.map(|_| ())
    }

    pub async fn lock_worktree(&self, path: &Path, reason: &str) -> Result<(), GitError> {
        let mut a = vec!["worktree".to_string(), "lock".into()];
        if !reason.is_empty() {
            a.extend(["--reason".into(), reason.into()]);
        }
        a.extend([
            "--end-of-options".into(),
            path.to_string_lossy().into_owned(),
        ]);
        self.git.run_async(a, Mode::User).await.map(|_| ())
    }

    pub async fn unlock_worktree(&self, path: &Path) -> Result<(), GitError> {
        self.git
            .run_async(
                [
                    "worktree".into(),
                    "unlock".into(),
                    "--end-of-options".into(),
                    path.to_string_lossy().into_owned(),
                ],
                Mode::User,
            )
            .await
            .map(|_| ())
    }

    pub async fn prune_worktrees(&self) -> Result<(), GitError> {
        self.git
            .run_async(["worktree", "prune"], Mode::User)
            .await
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    const FIXTURE: &[u8] = b"worktree C:/r\0HEAD f5cdb1f98ff4ec954a03d99240f6b220a638bad1\0branch refs/heads/main\0\0\
worktree C:/det\0HEAD f5cdb1f98ff4ec954a03d99240f6b220a638bad1\0detached\0locked on usb\0\0\
worktree C:/gone\0HEAD f5cdb1f98ff4ec954a03d99240f6b220a638bad1\0branch refs/heads/gb\0prunable gitdir file points to non-existent location\0\0\
worktree C:/w t\0HEAD f5cdb1f98ff4ec954a03d99240f6b220a638bad1\0branch refs/heads/feature/x\0locked\0\0";

    #[test]
    fn parses_porcelain_z() {
        let l = parse(FIXTURE).unwrap();
        assert_eq!(l.len(), 4);
        assert_eq!(l[0].branch.as_deref(), Some("main"));
        assert!(l[1].detached && l[1].branch.is_none());
        assert_eq!(l[1].locked.as_deref(), Some("on usb"));
        assert!(l[2].prunable.as_deref().unwrap().contains("non-existent"));
        assert_eq!(l[3].path, PathBuf::from("C:/w t"));
        assert_eq!(l[3].branch.as_deref(), Some("feature/x"));
        assert_eq!(l[3].locked.as_deref(), Some(""), "locked with no reason");
        assert_eq!(l[3].name(), "w t");
        let bare = parse(b"worktree /srv/r.git\0bare\0\0").unwrap();
        assert!(bare[0].bare && bare[0].head.is_none());
        assert!(parse(b"HEAD abc\0\0").is_err());
        assert!(held_elsewhere(&l, "gb", Path::new("C:/r")).is_some());
        assert!(held_elsewhere(&l, "main", Path::new("C:\\r\\")).is_none());
    }

    #[test]
    fn a_worktree_inside_the_work_tree_is_never_a_change_or_staged() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("main repo");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        std::fs::write(dir.join("a"), "a\n").unwrap();
        git(&dir, &["add", "a"]);
        git(&dir, &["commit", "-q", "-m", "one"]);
        git(
            &dir,
            &["worktree", "add", "-q", "-b", "side", "wt/side [1]"],
        );
        // Another repository's folder is not ours: it still shows.
        std::fs::create_dir(dir.join("other")).unwrap();
        init(&dir.join("other"));
        let repo = user_repo(&dir);
        let names = || -> Vec<String> {
            let st = repo.status().wait().unwrap();
            st.files.into_iter().map(|f| f.path).collect()
        };
        assert_eq!(names(), ["other/"]);
        std::fs::remove_dir_all(dir.join("other")).unwrap();
        assert_eq!(repo.worktree_changes(&dir).wait().unwrap(), 0);

        std::fs::write(dir.join("wt/note.txt"), "n\n").unwrap();
        let staged = || git(&dir, &["diff", "--cached", "--name-only"]);
        repo.stage_all().wait().unwrap();
        assert_eq!(staged().trim(), "wt/note.txt");
        repo.unstage_all().wait().unwrap();
        repo.stage(&["wt".into()]).wait().unwrap();
        assert_eq!(staged().trim(), "wt/note.txt");
        // Named outright it is refused too, never recorded as a submodule.
        repo.unstage_all().wait().unwrap();
        let _ = repo.stage(&["wt/side [1]/".into()]).wait();
        assert_eq!(staged().trim(), "");
    }

    #[test]
    fn add_list_lock_remove_prune_in_a_temp_repo() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("main repo");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        std::fs::write(dir.join("a"), "a\n").unwrap();
        git(&dir, &["add", "a"]);
        git(&dir, &["commit", "-q", "-m", "one"]);
        git(&dir, &["branch", "side"]);
        let repo = user_repo(&dir);
        let wt = tmp.path().join("side tree");
        repo.add_worktree(&wt, &Start::Branch("side".into()))
            .wait()
            .unwrap();
        let nb = tmp.path().join("new");
        repo.add_worktree(
            &nb,
            &Start::NewBranch {
                name: "feat/n".into(),
                at: "HEAD".into(),
            },
        )
        .wait()
        .unwrap();
        let l = repo.worktrees().wait().unwrap();
        assert_eq!(l.len(), 3);
        assert!(same_path(&l[0].path, &dir));
        let held = held_elsewhere(&l, "side", &dir).unwrap();
        assert!(same_path(&held.path, &wt));

        // Checking out a branch held elsewhere is refused by git, and recognised.
        let err = repo.checkout_branch("side").wait().unwrap_err();
        assert!(is_held_error(&err), "{err}");

        // Per-worktree status.
        std::fs::write(wt.join("b"), "b\n").unwrap();
        assert_eq!(repo.worktree_changes(&wt).wait().unwrap(), 1);
        assert_eq!(repo.worktree_changes(&dir).wait().unwrap(), 0);

        repo.lock_worktree(&nb, "on a stick").wait().unwrap();
        let l = repo.worktrees().wait().unwrap();
        let n = l.iter().find(|w| same_path(&w.path, &nb)).unwrap();
        assert_eq!(n.locked.as_deref(), Some("on a stick"));
        repo.unlock_worktree(&nb).wait().unwrap();

        // The main worktree is refused, and so is the one open (seen from the linked one).
        assert!(repo.remove_refusal(&dir).wait().unwrap().is_some());
        assert!(repo.remove_worktree(&dir, true).wait().is_err());
        assert!(dir.exists());
        let from_side = user_repo(&wt);
        assert!(from_side.remove_refusal(&wt).wait().unwrap().is_some());
        assert!(from_side.remove_worktree(&wt, true).wait().is_err());
        assert_eq!(repo.remove_refusal(&wt).wait().unwrap(), None);

        // Dirty: plain remove refuses, force works, and the branch stays.
        let err = repo.remove_worktree(&wt, false).wait().unwrap_err();
        assert!(is_dirty_error(&err), "{err}");
        repo.remove_worktree(&wt, true).wait().unwrap();
        assert!(!wt.exists());
        assert!(git(&dir, &["branch", "--list", "side"]).contains("side"));

        // A deleted folder becomes prunable, then prune clears it.
        std::fs::remove_dir_all(&nb).unwrap();
        let l = repo.worktrees().wait().unwrap();
        assert!(l.iter().any(|w| w.prunable.is_some()));
        repo.prune_worktrees().wait().unwrap();
        assert_eq!(repo.worktrees().wait().unwrap().len(), 1);
    }
}

#[cfg(test)]
mod linked_tests {
    use super::*;

    #[test]
    fn a_linked_worktree_has_a_git_file_and_a_main_checkout_a_git_folder() {
        let dir = tempfile::tempdir().unwrap();
        let main = dir.path().join("main");
        std::fs::create_dir_all(main.join(".git")).unwrap();
        let linked = dir.path().join("wt");
        std::fs::create_dir_all(&linked).unwrap();
        std::fs::write(linked.join(".git"), "gitdir: ../main/.git/worktrees/wt\n").unwrap();
        assert!(!is_linked(&main));
        assert!(is_linked(&linked));
        assert_eq!(main_folder(&linked), Some(main));
    }

    #[test]
    fn a_worktree_of_a_bare_repository_names_it_and_a_submodule_is_not_one() {
        let dir = tempfile::tempdir().unwrap();
        let (bare, wt) = (dir.path().join("app.git"), dir.path().join("wt"));
        std::fs::create_dir_all(&wt).unwrap();
        let points_at = |at: &str| std::fs::write(wt.join(".git"), format!("gitdir: {at}\n"));
        points_at(&bare.join("worktrees/wt").display().to_string()).unwrap();
        assert_eq!(main_folder(&wt), Some(bare));
        points_at("../.git/modules/wt").unwrap();
        assert!(!is_linked(&wt));
    }
}
