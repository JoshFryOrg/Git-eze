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
    emit(&root, 0, "", &mut rows);
    rows
}

fn emit(node: &Node, depth: usize, prefix: &str, rows: &mut Vec<TreeRow>) {
    for (name, child) in &node.folders {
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
        emit(child, depth + 1, &format!("{path}/"), rows);
    }
    let mut files = node.files.clone();
    files.sort();
    for (name, index) in files {
        rows.push(TreeRow::File { depth, name, index });
    }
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
    fn empty_list() {
        assert!(build(std::iter::empty::<&str>()).is_empty());
    }
}
