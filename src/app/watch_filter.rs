//! Which file events in a repository are worth a refresh. A build writing thousands of files into
//! `target/` or `node_modules/` must not make the app re-read the repository: only git's own
//! pointers (HEAD, refs, the staging area, in-progress operations) and files git does not ignore
//! change what is shown.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ignore::Match;
use ignore::gitignore::{Gitignore, GitignoreBuilder};

/// Files and folders directly under `.git` whose change is shown somewhere.
const GIT_DIR_WATCHED: &[&str] = &[
    "HEAD",
    "ORIG_HEAD",
    "FETCH_HEAD",
    "MERGE_HEAD",
    "CHERRY_PICK_HEAD",
    "REVERT_HEAD",
    "BISECT_LOG",
    "index",
    "packed-refs",
    "refs",
    "rebase-merge",
    "rebase-apply",
    "sequencer",
    "worktrees",
    "modules",
];

/// Decides per event path. Holds the `.gitignore` files read so far (one per folder), read again
/// when one of them changes.
pub struct WatchFilter {
    root: PathBuf,
    /// `.git/info/exclude` and the user's global excludes file.
    base: Gitignore,
    global: Gitignore,
    /// Folder (relative to the root) to the matcher of its own `.gitignore`, `None` when it has none.
    per_dir: HashMap<PathBuf, Option<Gitignore>>,
}

impl WatchFilter {
    pub fn new(root: &Path) -> Self {
        let mut b = GitignoreBuilder::new(root);
        b.add(root.join(".git").join("info").join("exclude"));
        let base = b.build().unwrap_or_else(|_| Gitignore::empty());
        let (global, _) = Gitignore::global();
        Self {
            root: root.to_path_buf(),
            base,
            global,
            per_dir: HashMap::new(),
        }
    }

    /// True when a change at `path` can change what the app shows.
    pub fn is_interesting(&mut self, path: &Path) -> bool {
        let Ok(rel) = path.strip_prefix(&self.root) else {
            return false;
        };
        let mut parts = rel.components();
        let Some(first) = parts.next() else {
            return false;
        };
        if first.as_os_str() == ".git" {
            let Some(second) = parts.next() else {
                return false;
            };
            let name = second.as_os_str().to_string_lossy();
            if name.ends_with(".lock") || path.to_string_lossy().ends_with(".lock") {
                return false;
            }
            return GIT_DIR_WATCHED.contains(&name.as_ref());
        }
        if path.file_name().is_some_and(|n| n == ".gitignore") {
            // Its rules change what is ignored, and may show or hide files.
            self.per_dir.clear();
            return true;
        }
        !self.ignored(rel)
    }

    /// Whether git ignores `rel` (or a folder above it), checking each folder's `.gitignore`
    /// from the deepest up, then `info/exclude`, then the global file, as git does.
    fn ignored(&mut self, rel: &Path) -> bool {
        // A deleted path cannot be asked whether it is a folder; treat it as a file, and every
        // parent folder is still checked as a folder below.
        let is_dir = self.root.join(rel).is_dir();
        let dirs: Vec<PathBuf> = rel.ancestors().skip(1).map(Path::to_path_buf).collect();
        // Deepest folder first: its rules win.
        let abs = self.root.join(rel);
        for dir in &dirs {
            if let Some(m) = self.dir_matcher(dir) {
                match m.matched_path_or_any_parents(&abs, is_dir) {
                    Match::Ignore(_) => return true,
                    Match::Whitelist(_) => return false,
                    Match::None => {}
                }
            }
        }
        for g in [&self.base, &self.global] {
            match g.matched_path_or_any_parents(rel, is_dir) {
                Match::Ignore(_) => return true,
                Match::Whitelist(_) => return false,
                Match::None => {}
            }
        }
        false
    }

    fn dir_matcher(&mut self, dir: &Path) -> Option<&Gitignore> {
        let root = &self.root;
        self.per_dir
            .entry(dir.to_path_buf())
            .or_insert_with(|| {
                let file = root.join(dir).join(".gitignore");
                if !file.is_file() {
                    return None;
                }
                let mut b = GitignoreBuilder::new(root.join(dir));
                b.add(file);
                b.build().ok()
            })
            .as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::WatchFilter;
    use std::fs;

    #[test]
    fn ignored_build_output_and_git_internals_are_quiet() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join(".git/objects/ab")).unwrap();
        fs::create_dir_all(root.join(".git/refs/heads")).unwrap();
        fs::create_dir_all(root.join("target/debug")).unwrap();
        fs::create_dir_all(root.join("web/node_modules/x")).unwrap();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join(".gitignore"), "target/\n*.log\n").unwrap();
        fs::write(root.join("web/.gitignore"), "node_modules/\n!keep.log\n").unwrap();
        let mut f = WatchFilter::new(root);
        assert!(!f.is_interesting(&root.join("target/debug/app.exe")));
        assert!(!f.is_interesting(&root.join("target")));
        assert!(!f.is_interesting(&root.join("web/node_modules/x/a.js")));
        assert!(!f.is_interesting(&root.join("build.log")));
        assert!(f.is_interesting(&root.join("web/keep.log")));
        assert!(f.is_interesting(&root.join("src/main.rs")));
        assert!(f.is_interesting(&root.join("src/deleted.rs")));
        assert!(!f.is_interesting(&root.join(".git/objects/ab/cdef")));
        assert!(!f.is_interesting(&root.join(".git/logs/HEAD")));
        assert!(!f.is_interesting(&root.join(".git/index.lock")));
        assert!(!f.is_interesting(&root.join(".git/refs/heads/main.lock")));
        assert!(f.is_interesting(&root.join(".git/index")));
        assert!(f.is_interesting(&root.join(".git/HEAD")));
        assert!(f.is_interesting(&root.join(".git/refs/heads/main")));
        assert!(f.is_interesting(&root.join(".git/MERGE_HEAD")));
        assert!(!f.is_interesting(&root.join(".git")));
        // A changed .gitignore is itself interesting and its new rules apply.
        fs::write(root.join(".gitignore"), "*.log\n").unwrap();
        assert!(f.is_interesting(&root.join(".gitignore")));
        assert!(f.is_interesting(&root.join("target/debug/app.exe")));
    }
}
