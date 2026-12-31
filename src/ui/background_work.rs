//! Every `background_spawn` left in the app, and why it is there (`rulebook/ui.md`). Waiting
//! on a program or the network is awaited on the foreground executor, holding no thread; GPUI's
//! background pool (about one thread per core) is only for work that computes or reads the
//! local disk and never waits on `git`, a provider, `claude` or the network. A new
//! `background_spawn` is added to this list with its reason, or the test fails.

/// (file under `src/`, how many `background_spawn(` calls, what they do).
#[cfg(test)]
const ALLOWED: &[(&str, usize, &str)] = &[
    (
        "ui/app_state.rs",
        2,
        "finding josh and claude on disk (PATH and the tools folder); finding the repositories in \
         the repositories folder",
    ),
    (
        "ui/tab/editor.rs",
        3,
        "the editor's file load, checked save and on-disk change check",
    ),
    (
        "ui/tab/explore.rs",
        1,
        "syntax colours for a blamed file, after the awaited read",
    ),
    (
        "ui/tab/file_preview.rs",
        2,
        "drawing PDF pages, font samples and pictures, and highlighted text, after the awaited read",
    ),
    (
        "ui/tab/precommit.rs",
        1,
        "reading the start of the files about to be committed, to warn about secrets and dumps",
    ),
    (
        "ui/tab/signing.rs",
        1,
        "listing SSH keys in the .ssh folder",
    ),
    (
        "ui/tab/staging.rs",
        1,
        "scanning working-tree files for conflict markers",
    ),
    (
        "ui/terminal.rs",
        1,
        "finding the shell on disk and making its pseudoterminal; its output is read on a thread \
         of its own, never here",
    ),
    (
        "ui/tab/worktrees.rs",
        1,
        "adding up the LFS store's size on disk",
    ),
    (
        "ui/tab/lifecycle.rs",
        4,
        "parsing a patch and laying out its rows after the awaited read; reading its \
         working-tree side and colouring its rows; reading .gitattributes on refresh; merging a refresh's page into the loaded graph",
    ),
    (
        "ui/shell.rs",
        1,
        "telling a dropped folder from a dropped file",
    ),
    ("ui/tab.rs", 1, "checking the folder being opened exists"),
    (
        "ui/tab/github/logs.rs",
        1,
        "reading a CI job's whole log format into lines, after the awaited read",
    ),
    (
        "ui/tab/github/pictures.rs",
        2,
        "looking in the picture cache, then checking a fetched picture's bytes and writing it \
         there, after the awaited provider read",
    ),
    (
        "ui/tab/branches.rs",
        1,
        "laying the graph out again after a branch is pinned",
    ),
    (
        "ui/tab/worktrees/lfs_view.rs",
        1,
        "reading an LFS image and writing it to the preview cache, after the awaited git read",
    ),
];

#[cfg(test)]
mod tests {
    use super::ALLOWED;

    fn count_in(dir: &std::path::Path, root: &std::path::Path, out: &mut Vec<(String, usize)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                count_in(&p, root, out);
            } else if p.extension().is_some_and(|x| x == "rs")
                && p.file_name() != Some("background_work.rs".as_ref())
            {
                let text = std::fs::read_to_string(&p).unwrap();
                let n = text.matches("background_spawn(").count();
                if n > 0 {
                    let rel = p
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/");
                    out.push((rel, n));
                }
            }
        }
    }

    #[test]
    fn every_background_spawn_does_cpu_or_disk_work_only() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        count_in(&root, &root, &mut found);
        found.sort();
        let mut allowed: Vec<(String, usize)> = ALLOWED
            .iter()
            .map(|(f, n, _)| (f.to_string(), *n))
            .collect();
        allowed.sort();
        assert_eq!(
            found, allowed,
            "a background_spawn was added or removed: await program and network work on the \
             foreground (cx.spawn) and list only CPU or disk work in ALLOWED, with its reason"
        );
    }
}
