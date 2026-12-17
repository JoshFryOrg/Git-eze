//! Folds a flat list of slash-separated names (branches, tags) into folders for the left panel:
//! `feature/a/b` shows as folder `feature` > folder `a` > `b`. Unlike `file_tree`, single-child
//! folders are never merged, so each slash is one level. Folders come before names at each level,
//! both in name order; each folder carries how many names sit below it.

use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameRow {
    Folder {
        depth: usize,
        name: String,
        /// The folder's full path (`feature/a`), the key its open or closed state is kept under.
        path: String,
        /// Names anywhere below this folder.
        count: usize,
    },
    /// `index` points back into the list the tree was built from; `name` is the last part.
    Leaf {
        depth: usize,
        name: String,
        index: usize,
    },
}

impl NameRow {
    pub fn depth(&self) -> usize {
        match self {
            NameRow::Folder { depth, .. } | NameRow::Leaf { depth, .. } => *depth,
        }
    }
}

#[derive(Default)]
struct Node {
    folders: BTreeMap<String, Node>,
    leaves: Vec<(String, usize)>,
}

impl Node {
    fn count(&self) -> usize {
        self.leaves.len() + self.folders.values().map(Node::count).sum::<usize>()
    }
}

pub fn build<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<NameRow> {
    let mut root = Node::default();
    for (index, full) in names.into_iter().enumerate() {
        let mut parts: Vec<&str> = full.split('/').filter(|p| !p.is_empty()).collect();
        let Some(leaf) = parts.pop() else { continue };
        let mut node = &mut root;
        for part in parts {
            node = node.folders.entry(part.to_string()).or_default();
        }
        node.leaves.push((leaf.to_string(), index));
    }
    let mut rows = Vec::new();
    emit(&root, 0, "", &mut rows);
    rows
}

fn emit(node: &Node, depth: usize, prefix: &str, rows: &mut Vec<NameRow>) {
    for (name, child) in &node.folders {
        let path = format!("{prefix}{name}");
        rows.push(NameRow::Folder {
            depth,
            name: name.clone(),
            path: path.clone(),
            count: child.count(),
        });
        emit(child, depth + 1, &format!("{path}/"), rows);
    }
    let mut leaves = node.leaves.clone();
    leaves.sort();
    for (name, index) in leaves {
        rows.push(NameRow::Leaf { depth, name, index });
    }
}

/// The rows shown when only folders `is_open` says are open: a closed folder's own row shows,
/// nothing below it. Returns indexes into `rows`.
pub fn visible(rows: &[NameRow], is_open: impl Fn(&str) -> bool) -> Vec<usize> {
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
        if let NameRow::Folder { depth, path, .. } = row
            && !is_open(path)
        {
            hidden_below = Some(*depth);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use NameRow::*;

    fn f(depth: usize, name: &str, path: &str, count: usize) -> NameRow {
        Folder {
            depth,
            name: name.into(),
            path: path.into(),
            count,
        }
    }
    fn l(depth: usize, name: &str, index: usize) -> NameRow {
        Leaf {
            depth,
            name: name.into(),
            index,
        }
    }

    #[test]
    fn each_slash_is_one_folder_level_with_counts() {
        let rows = build(["main", "feature/a/b", "feature/c", "v/1"]);
        assert_eq!(
            rows,
            vec![
                f(0, "feature", "feature", 2),
                f(1, "a", "feature/a", 1),
                l(2, "b", 1),
                l(1, "c", 2),
                f(0, "v", "v", 1),
                l(1, "1", 3),
                l(0, "main", 0),
            ]
        );
    }

    #[test]
    fn a_closed_folder_hides_everything_below_it() {
        let rows = build(["feature/a/b", "feature/c", "main"]);
        let shown = visible(&rows, |p| p != "feature/a");
        let names: Vec<_> = shown
            .iter()
            .map(|&i| match &rows[i] {
                Folder { name, .. } | Leaf { name, .. } => name.as_str(),
            })
            .collect();
        assert_eq!(names, ["feature", "a", "c", "main"]);
        assert_eq!(visible(&rows, |p| p != "feature").len(), 2);
    }

    #[test]
    fn flat_names_stay_flat() {
        assert_eq!(build(["b", "a"]), vec![l(0, "a", 1), l(0, "b", 0)]);
    }
}
