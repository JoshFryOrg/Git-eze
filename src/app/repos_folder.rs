//! The repositories inside the user's repositories folder (`Settings::repos_folder`), listed on the
//! empty window and in the repository switcher (maintainer, 2026-12-31).

use std::path::{Path, PathBuf};

use crate::git::worktree;

/// Every repository in `folder` and one folder further down (`repos/team/app`), by name. A
/// repository is never searched inside, and a linked worktree is left out: it shows under its own
/// repository. Reads the disk, so it runs off the UI thread.
pub fn find(folder: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for child in folders_in(folder) {
        if is_repo(&child) {
            out.push(child);
        } else if !worktree::is_linked(&child) {
            out.extend(folders_in(&child).into_iter().filter(|p| is_repo(p)));
        }
    }
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    out.sort_by_key(|p| (name(p), p.clone()));
    out
}

/// The folders directly in `folder`, hidden ones left out. One that cannot be read holds none.
fn folders_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

/// A checkout (`.git` inside), or a bare repository.
fn is_repo(folder: &Path) -> bool {
    let checkout = folder.join(".git").exists() && !worktree::is_linked(folder);
    checkout || (folder.join("HEAD").is_file() && folder.join("objects").is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_repositories_two_folders_down_and_leaves_worktrees_out() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        for p in [
            "zoo/.git",
            "Api/.git",
            "Api/inner/.git",
            "team/web/.git",
            "team/deep/er/.git",
            "bare.git/objects",
            "notes",
            ".hidden/.git",
            "api-fix",
        ] {
            std::fs::create_dir_all(at(p)).unwrap();
        }
        std::fs::write(at("bare.git/HEAD"), "ref: refs/heads/main\n").unwrap();
        std::fs::write(at("api-fix/.git"), "gitdir: ../Api/.git/worktrees/api-fix").unwrap();
        std::fs::write(at("a file"), "").unwrap();
        assert_eq!(
            find(dir.path()),
            [at("Api"), at("bare.git"), at("team/web"), at("zoo")]
        );
        assert!(find(&at("nowhere")).is_empty());
    }
}
