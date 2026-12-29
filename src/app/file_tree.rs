//! Lays out a flat list of changed paths as a folder tree (the "Tree" view of a file list).
//! Folders come before files at each level; a folder with a single child folder is shown merged
//! ("src/ui") so deep paths do not waste rows.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TreeRow {
    Folder {
        depth: usize,
        name: String,
        /// The folder's full path from the repository root (`src/ui`), for its menu.
        path: String,
    },
    /// `index` points back into the list the tree was built from.
    File {
        depth: usize,
        name: String,
        index: usize,
    },
}

#[derive(Default)]
struct Node {
    folders: BTreeMap<String, Node>,
    files: Vec<(String, usize)>,
}

pub fn build<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<TreeRow> {
    build_in(paths, false)
}

/// As [`build`], each level from Z to A when `descending`; folders still come before files.
pub fn build_in<'a>(paths: impl IntoIterator<Item = &'a str>, descending: bool) -> Vec<TreeRow> {
    let mut root = Node::default();
    for (index, path) in paths.into_iter().enumerate() {
        let mut parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
        let Some(file) = parts.pop() else { continue };
        let mut node = &mut root;
        for part in parts {
            node = node.folders.entry(part.to_string()).or_default();
        }
        node.files.push((file.to_string(), index));
    }
    let mut rows = Vec::new();
    emit(&root, 0, "", descending, &mut rows);
    rows
}

fn emit(node: &Node, depth: usize, prefix: &str, descending: bool, rows: &mut Vec<TreeRow>) {
    let mut folders: Vec<_> = node.folders.iter().collect();
    if descending {
        folders.reverse();
    }
    for (name, child) in folders {
        let (mut name, mut child) = (name.clone(), child);
        while child.files.is_empty() && child.folders.len() == 1 {
            let (next_name, next) = child.folders.iter().next().expect("one folder");
            name = format!("{name}/{next_name}");
            child = next;
        }
        let path = format!("{prefix}{name}");
        rows.push(TreeRow::Folder {
            depth,
            name,
            path: path.clone(),
        });
        emit(child, depth + 1, &format!("{path}/"), descending, rows);
    }
    let mut files = node.files.clone();
    files.sort();
    if descending {
        files.reverse();
    }
    for (name, index) in files {
        rows.push(TreeRow::File { depth, name, index });
    }
}

impl TreeRow {
    pub fn depth(&self) -> usize {
        match self {
            TreeRow::Folder { depth, .. } | TreeRow::File { depth, .. } => *depth,
        }
    }
}

/// The rows to show when only the folders `is_open` says are expanded: a closed folder's own row
/// shows, everything below it does not. Returns indexes into `rows`.
pub fn visible(rows: &[TreeRow], is_open: impl Fn(&str) -> bool) -> Vec<usize> {
    let mut out = Vec::new();
    let mut hidden_below: Option<usize> = None;
    for (i, row) in rows.iter().enumerate() {
        if let Some(d) = hidden_below {
            if row.depth() > d {
                continue;
            }
            hidden_below = None;
        }
        out.push(i);
        if let TreeRow::Folder { depth, path, .. } = row
            && !is_open(path)
        {
            hidden_below = Some(*depth);
        }
    }
    out
}

/// The list indexes of every file below the folder at `rows[at]`, for its collapsed count.
pub fn files_under(rows: &[TreeRow], at: usize) -> Vec<usize> {
    let depth = rows[at].depth();
    rows[at + 1..]
        .iter()
        .take_while(|r| r.depth() > depth)
        .filter_map(|r| match r {
            TreeRow::File { index, .. } => Some(*index),
            TreeRow::Folder { .. } => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use TreeRow::*;

    #[test]
    fn folders_first_merged_chains_and_indexes_kept() {
        let rows = build([
            "README.md",
            "src/ui/a.rs",
            "src/ui/b.rs",
            "docs/x/y/z.md",
            "src/main.rs",
        ]);
        assert_eq!(
            rows,
            vec![
                Folder {
                    depth: 0,
                    name: "docs/x/y".into(),
                    path: "docs/x/y".into()
                },
                File {
                    depth: 1,
                    name: "z.md".into(),
                    index: 3
                },
                Folder {
                    depth: 0,
                    name: "src".into(),
                    path: "src".into()
                },
                Folder {
                    depth: 1,
                    name: "ui".into(),
                    path: "src/ui".into()
                },
                File {
                    depth: 2,
                    name: "a.rs".into(),
                    index: 1
                },
                File {
                    depth: 2,
                    name: "b.rs".into(),
                    index: 2
                },
                File {
                    depth: 1,
                    name: "main.rs".into(),
                    index: 4
                },
                File {
                    depth: 0,
                    name: "README.md".into(),
                    index: 0
                },
            ]
        );
    }

    #[test]
    fn closed_folders_hide_their_contents_and_count_them() {
        let rows = build(["README.md", "src/ui/a.rs", "src/ui/b.rs", "src/main.rs"]);
        // src, ui, a, b, main, README
        assert_eq!(visible(&rows, |_| false), vec![0, 5]);
        assert_eq!(visible(&rows, |p| p == "src"), vec![0, 1, 4, 5]);
        assert_eq!(visible(&rows, |_| true), vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(files_under(&rows, 0), vec![1, 2, 3]);
        assert_eq!(files_under(&rows, 1), vec![1, 2]);
    }

    #[test]
    fn empty_list() {
        assert!(build(std::iter::empty::<&str>()).is_empty());
    }

    #[test]
    fn z_to_a_turns_every_level_round_with_folders_still_first() {
        let rows = build_in(["a/x", "a/y", "b/z", "m", "n"], true);
        let names: Vec<_> = rows
            .iter()
            .map(|r| match r {
                TreeRow::Folder { name, .. } | TreeRow::File { name, .. } => name.as_str(),
            })
            .collect();
        assert_eq!(names, ["b", "z", "a", "y", "x", "n", "m"]);
    }
}
