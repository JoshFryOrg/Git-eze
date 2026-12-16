//! Which views show which repository, across every window and tab. One entry per repository
//! (keyed by its folder, however it was spelled), so the app keeps one file watcher per repository
//! and a change seen by any view reaches every view of that repository.

use std::path::{Path, PathBuf};

/// The key two spellings of one folder share: forward slashes, no trailing slash, and (on
/// Windows, where paths ignore case) lower case.
pub fn key(path: &Path) -> String {
    let mut k = path.to_string_lossy().replace('\\', "/");
    while k.len() > 1 && k.ends_with('/') {
        k.pop();
    }
    if cfg!(windows) {
        k = k.to_lowercase();
    }
    k
}

/// The views of each open repository. `V` is a handle to a view (a weak entity in the app, a
/// number in tests).
#[derive(Debug)]
pub struct Hub<V> {
    entries: Vec<Entry<V>>,
}

#[derive(Debug)]
struct Entry<V> {
    key: String,
    path: PathBuf,
    views: Vec<V>,
}

impl<V> Default for Hub<V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
        }
    }
}

impl<V: Clone> Hub<V> {
    /// Adds a view of `path`. True when it is the repository's first view (start watching it).
    pub fn acquire(&mut self, path: &Path, view: V) -> bool {
        let k = key(path);
        if let Some(e) = self.entries.iter_mut().find(|e| e.key == k) {
            e.views.push(view);
            return false;
        }
        self.entries.push(Entry {
            key: k,
            path: path.to_path_buf(),
            views: vec![view],
        });
        true
    }

    /// Removes the views of `path` that `is_it` picks. True when none is left (stop watching).
    pub fn release(&mut self, path: &Path, is_it: impl Fn(&V) -> bool) -> bool {
        let k = key(path);
        let Some(i) = self.entries.iter().position(|e| e.key == k) else {
            return false;
        };
        self.entries[i].views.retain(|v| !is_it(v));
        if self.entries[i].views.is_empty() {
            self.entries.remove(i);
            return true;
        }
        false
    }

    /// Every view of `path`: each is told when the repository changes.
    pub fn views(&self, path: &Path) -> Vec<V> {
        let k = key(path);
        self.entries
            .iter()
            .find(|e| e.key == k)
            .map(|e| e.views.clone())
            .unwrap_or_default()
    }

    /// The open repositories, as first opened.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.entries.iter().map(|e| e.path.as_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_views_of_one_repo_share_an_entry_and_both_hear_a_change() {
        let mut hub = Hub::default();
        assert!(hub.acquire(Path::new("/r/one"), 1));
        // The same folder spelled another way joins the same entry: one watcher.
        let other = if cfg!(windows) {
            "\\R\\One\\"
        } else {
            "/r/one/"
        };
        assert!(!hub.acquire(Path::new(other), 2));
        assert!(hub.acquire(Path::new("/r/two"), 3));
        // A commit seen in either view refreshes both, and not the other repository's view.
        assert_eq!(hub.views(Path::new("/r/one")), vec![1, 2]);
        assert_eq!(hub.views(Path::new("/r/two")), vec![3]);
        assert!(!hub.release(Path::new("/r/one"), |v| *v == 1));
        assert_eq!(hub.views(Path::new(other)), vec![2]);
        assert!(hub.release(Path::new("/r/one"), |v| *v == 2));
        assert!(hub.views(Path::new("/r/one")).is_empty());
        assert_eq!(hub.paths().count(), 1);
        assert!(!hub.release(Path::new("/nowhere"), |_| true));
    }
}
