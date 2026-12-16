//! Stacked branches (N2a): a chain of branches, each built on the one below, rebased in one go
//! with `git rebase --update-refs`, pushed together, and opened as one change request per layer.
//!
//! A stack is remembered per repository in the app's settings (`RepoPrefs::stacks`), never in
//! git's config. It is named by its top branch.

use serde::{Deserialize, Serialize};

use super::GitError;
use super::repo::Repo;
use super::runner::Mode;
use crate::forge::{Forge, NewChangeRequest};

/// A chain of branches: `base` (the branch it grows from, e.g. `main`), then `branches`, bottom
/// first, each built on the one before.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stack {
    pub base: String,
    pub branches: Vec<String>,
}

impl Stack {
    /// The top branch, which names the stack.
    pub fn top(&self) -> Option<&str> {
        self.branches.last().map(String::as_str)
    }

    /// Each layer as (head, base): the bottom one on the stack's base, each other on the one
    /// below it. Pure.
    pub fn layers(&self) -> Vec<(String, String)> {
        let mut below = self.base.clone();
        self.branches
            .iter()
            .map(|b| {
                let pair = (b.clone(), below.clone());
                below = b.clone();
                pair
            })
            .collect()
    }

    /// Holds `branch` (or is based on it).
    pub fn holds(&self, branch: &str) -> bool {
        self.branches.iter().any(|b| b == branch)
    }
}

/// Orders branches into a stack by how many commits each has over the base (fewest first);
/// `counts` is (branch, commits over base). Branches with the same count cannot be stacked on
/// each other, so the result is `None`. Pure.
pub fn order(base: &str, mut counts: Vec<(String, usize)>) -> Option<Stack> {
    counts.retain(|(b, n)| b != base && *n > 0);
    counts.sort_by_key(|(_, n)| *n);
    if counts.windows(2).any(|w| w[0].1 == w[1].1) || counts.is_empty() {
        return None;
    }
    Some(Stack {
        base: base.to_string(),
        branches: counts.into_iter().map(|(b, _)| b).collect(),
    })
}

/// What opening the stack's change requests did, per layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    /// A new change request, its URL.
    Created {
        head: String,
        base: String,
        url: String,
    },
    /// One was open for this head already.
    Existing { head: String, number: u64 },
}

/// Opens a change request for every layer that has none, each based on the layer below, so a
/// reviewer sees only that layer's commits. Layers that have one are left alone.
pub fn open_change_requests(forge: &dyn Forge, stack: &Stack) -> Result<Vec<Opened>, GitError> {
    let open = forge.change_requests()?;
    let mut out = Vec::new();
    for (head, base) in stack.layers() {
        if let Some(cr) = open.iter().find(|c| c.head_branch == head) {
            out.push(Opened::Existing {
                head,
                number: cr.number,
            });
            continue;
        }
        let url = forge.create_change_request(&NewChangeRequest {
            head: head.clone(),
            base: base.clone(),
            title: head.clone(),
            body: String::new(),
            draft: false,
            reviewers: Vec::new(),
            labels: Vec::new(),
        })?;
        out.push(Opened::Created { head, base, url });
    }
    Ok(out)
}

impl Repo {
    /// The local branches between `base` and `top` (both ends' tips on one line), ordered into a
    /// stack, `top` included. `None` when they do not form a single chain.
    pub fn detect_stack(&self, base: &str, top: &str) -> Result<Option<Stack>, GitError> {
        let out = self.git.run(
            [
                "for-each-ref",
                "--format=%(refname:short)",
                &format!("--merged={top}"),
                &format!("--no-merged={base}"),
                "refs/heads/",
            ],
            Mode::Background,
        )?;
        let mut counts = Vec::new();
        for b in String::from_utf8_lossy(&out)
            .lines()
            .filter(|l| !l.is_empty())
        {
            let n = self.git.run(
                ["rev-list", "--count", &format!("{base}..{b}"), "--"],
                Mode::Background,
            )?;
            let n = String::from_utf8_lossy(&n).trim().parse().unwrap_or(0);
            counts.push((b.to_string(), n));
        }
        Ok(order(base, counts))
    }

    /// Backs every branch up (N1c), checks out the top and replays the whole stack onto its base
    /// with `git rebase --update-refs`, so every lower branch moves with it. Stops, like any
    /// rebase, on conflicts.
    pub fn rebase_stack(&self, stack: &Stack) -> Result<(), GitError> {
        let Some(top) = stack.top() else {
            return Ok(());
        };
        for b in &stack.branches {
            self.backup("rebase-stack", b, b)?;
        }
        self.git.run(["switch", "--quiet", top], Mode::User)?;
        self.git.run(
            ["rebase", "--update-refs", "--no-autosquash", &stack.base],
            Mode::User,
        )?;
        Ok(())
    }

    /// Pushes every branch of the stack to `remote` in one push, each with a lease (a rebased
    /// stack rewrites them), setting upstreams.
    pub fn push_stack(&self, stack: &Stack, remote: &str) -> Result<(), GitError> {
        let mut args: Vec<String> = [
            "push",
            "--force-with-lease",
            "--force-if-includes",
            "--set-upstream",
            remote,
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        args.extend(stack.branches.iter().cloned());
        self.git.run(args, Mode::User)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::capabilities::Capabilities;
    use crate::forge::fake::FakeForge;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn stack() -> Stack {
        Stack {
            base: "main".into(),
            branches: vec!["a".into(), "b".into(), "c".into()],
        }
    }

    #[test]
    fn each_layer_is_based_on_the_one_below() {
        assert_eq!(
            stack().layers(),
            vec![
                ("a".to_string(), "main".to_string()),
                ("b".into(), "a".into()),
                ("c".into(), "b".into())
            ]
        );
        assert_eq!(stack().top(), Some("c"));
    }

    #[test]
    fn branches_order_by_their_commits_over_the_base() {
        let s = order(
            "main",
            vec![
                ("c".into(), 3),
                ("a".into(), 1),
                ("main".into(), 0),
                ("b".into(), 2),
            ],
        )
        .unwrap();
        assert_eq!(s, stack());
        // Two side by side are not a chain.
        assert!(order("main", vec![("a".into(), 1), ("b".into(), 1)]).is_none());
        assert!(order("main", vec![]).is_none());
    }

    #[test]
    fn opens_a_change_request_per_layer_except_ones_already_open() {
        let mut f = FakeForge::new(Capabilities::ALL);
        let mut open = crate::forge::ChangeRequest {
            number: 7,
            ..Default::default()
        };
        open.head_branch = "b".into();
        f.change_requests = vec![open];
        let got = open_change_requests(&f, &stack()).unwrap();
        assert_eq!(
            got[1],
            Opened::Existing {
                head: "b".into(),
                number: 7
            }
        );
        assert!(
            matches!(&got[2], Opened::Created { head, base, .. } if head == "c" && base == "b")
        );
        assert_eq!(
            f.calls(),
            ["change_requests", "create a -> main", "create c -> b"]
        );
    }

    fn commit(dir: &std::path::Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", file]);
        git(dir, &["commit", "-q", "-m", file]);
    }

    #[test]
    fn detects_rebases_and_pushes_a_whole_stack() {
        let tmp = tempfile::tempdir().unwrap();
        let remote = tmp.path().join("r.git");
        git(tmp.path(), &["init", "-q", "--bare", "-b", "main", "r.git"]);
        let dir = tmp.path().join("w");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        commit(&dir, "base", "0\n");
        git(&dir, &["switch", "-q", "-c", "a"]);
        commit(&dir, "a", "a\n");
        git(&dir, &["switch", "-q", "-c", "b"]);
        commit(&dir, "b", "b\n");
        git(&dir, &["switch", "-q", "main"]);
        commit(&dir, "m", "m\n");
        let repo = user_repo(&dir);
        let s = repo.detect_stack("main", "b").unwrap().unwrap();
        assert_eq!(s.branches, ["a", "b"]);

        repo.rebase_stack(&s).unwrap();
        // Both branches now sit on main's new commit, b still on a.
        let on_main = |b: &str| {
            git(&dir, &["merge-base", "--is-ancestor", "main", b]);
        };
        on_main("a");
        on_main("b");
        git(&dir, &["merge-base", "--is-ancestor", "a", "b"]);
        assert_eq!(repo.backups().unwrap().len(), 2);

        git(
            &dir,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        );
        repo.push_stack(&s, "origin").unwrap();
        let heads = git(
            &remote,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
        );
        assert!(heads.contains('a') && heads.contains('b'), "{heads}");
    }
}
