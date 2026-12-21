//! Stacked branches (N2a): a chain of branches, each built on the one below, rebased in one go
//! with `git rebase --update-refs`, pushed together, and opened as one change request per layer.
//!
//! Each layer remembers its parent in repository-local `branch.<name>.stackParent`, through
//! the user's git. A stack is named by its top branch.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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
    fn validate(&self) -> Result<(), GitError> {
        let names: BTreeSet<_> = self.branches.iter().collect();
        if names.is_empty() || names.len() != self.branches.len() || names.contains(&self.base) {
            return Err(GitError::Other(
                "a stack needs distinct layers above its base".into(),
            ));
        }
        Ok(())
    }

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

/// `git config --null --get-regexp`: key, newline, value, NUL. Subsection case is preserved.
fn parse_parents(bytes: &[u8]) -> Result<BTreeMap<String, String>, GitError> {
    let text = std::str::from_utf8(bytes).map_err(|e| GitError::Other(e.to_string()))?;
    let mut links = BTreeMap::new();
    for row in text.split('\0').filter(|s| !s.is_empty()) {
        let (key, parent) = row
            .split_once('\n')
            .ok_or_else(|| GitError::Other("invalid stack config record".into()))?;
        let head = key
            .strip_prefix("branch.")
            .and_then(|s| s.strip_suffix(".stackparent"))
            .ok_or_else(|| GitError::Other("invalid stack config key".into()))?;
        if links.insert(head.to_string(), parent.to_string()).is_some() {
            return Err(GitError::Other(format!(
                "multiple stack parents for {head}"
            )));
        }
    }
    Ok(links)
}

/// A base may have several independent stacks; a layer cannot fork into two stacks.
fn chains(links: &BTreeMap<String, String>) -> Result<Vec<Stack>, GitError> {
    let mut children = BTreeMap::<&str, usize>::new();
    for parent in links.values() {
        *children.entry(parent).or_default() += 1;
    }
    if children
        .iter()
        .any(|(p, n)| *n > 1 && links.contains_key(*p))
    {
        return Err(GitError::Other(
            "stack layers must form a chain, not a fork".into(),
        ));
    }
    // Check every node, including a cycle disconnected from the valid tops.
    for head in links.keys() {
        let mut seen = BTreeSet::new();
        let mut at = head;
        while let Some(parent) = links.get(at) {
            if !seen.insert(at) {
                return Err(GitError::Other("stack parents contain a cycle".into()));
            }
            at = parent;
        }
    }
    let mut out = Vec::new();
    for top in links.keys().filter(|h| !children.contains_key(h.as_str())) {
        let mut branches = Vec::new();
        let mut at = top;
        while let Some(parent) = links.get(at) {
            branches.push(at.clone());
            at = parent;
        }
        branches.reverse();
        out.push(Stack {
            base: at.clone(),
            branches,
        });
    }
    Ok(out)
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
pub async fn open_change_requests(
    forge: &dyn Forge,
    stack: &Stack,
) -> Result<Vec<Opened>, GitError> {
    stack.validate()?;
    let open = forge.change_requests().await?;
    let mut out = Vec::new();
    for (head, base) in stack.layers() {
        if let Some(cr) = open.iter().find(|c| c.head_branch == head) {
            out.push(Opened::Existing {
                head,
                number: cr.number,
            });
            continue;
        }
        let url = forge
            .create_change_request(&NewChangeRequest {
                head: head.clone(),
                base: base.clone(),
                title: head.clone(),
                body: String::new(),
                draft: false,
                reviewers: Vec::new(),
                labels: Vec::new(),
                assignees: Vec::new(),
            })
            .await?;
        out.push(Opened::Created { head, base, url });
    }
    Ok(out)
}

impl Repo {
    /// Raw parent links, including stale names, so rename/delete can repair references.
    pub(super) async fn stack_parents(&self) -> Result<BTreeMap<String, String>, GitError> {
        let bytes = self
            .git
            .run_accepting_with_input_async(
                [
                    "config",
                    "--local",
                    "--null",
                    "--get-regexp",
                    r"^branch\..*\.stackparent$",
                ],
                Mode::Background,
                None,
                &[0, 1],
            )
            .await?;
        parse_parents(&bytes)
    }

    /// Reads validated chains from repository-local config. Invalid metadata is reported,
    /// never silently dropped or used for a destructive operation.
    pub async fn stacks(&self) -> Result<Vec<Stack>, GitError> {
        let links = self.stack_parents().await?;
        self.validate_stack_links(&links).await?;
        chains(&links)
    }

    async fn validate_stack_links(&self, links: &BTreeMap<String, String>) -> Result<(), GitError> {
        chains(links)?;
        let out = self
            .git
            .run_async(
                ["for-each-ref", "--format=%(refname:strip=2)", "refs/heads/"],
                Mode::Background,
            )
            .await?;
        let local = String::from_utf8_lossy(&out);
        let names: BTreeSet<_> = local.lines().collect();
        let needed: BTreeSet<_> = links.keys().chain(links.values()).collect();
        for name in needed {
            self.check_branch_name(name).await?;
            if !names.contains(name.as_str()) {
                return Err(GitError::Other(format!(
                    "stack branch {name:?} no longer exists; repair its stackParent metadata"
                )));
            }
        }
        Ok(())
    }

    /// Saves a chain, replacing the old stacks that share its layers, as before.
    pub async fn mark_stack(&self, stack: &Stack) -> Result<(), GitError> {
        stack.validate()?;
        let old = self.stack_parents().await?;
        let mut links = old.clone();
        for previous in chains(&old)? {
            if previous.branches.iter().any(|b| stack.holds(b)) {
                for b in previous.branches {
                    links.remove(&b);
                }
            }
        }
        for (head, parent) in stack.layers() {
            links.insert(head, parent);
        }
        self.validate_stack_links(&links).await?;
        self.write_stack_links(&old, &links).await
    }

    /// Forgets metadata only; refs and upstreams remain unchanged.
    pub async fn forget_stack(&self, branch: &str) -> Result<(), GitError> {
        let old = self.stack_parents().await?;
        let stack = chains(&old)?
            .into_iter()
            .find(|s| s.holds(branch))
            .ok_or_else(|| GitError::Other(format!("{branch} is in no stack here")))?;
        self.forget_stack_chain(&stack).await
    }

    /// Forgets an already read chain, including in a dry-run legacy migration.
    pub async fn forget_stack_chain(&self, stack: &Stack) -> Result<(), GitError> {
        stack.validate()?;
        for b in &stack.branches {
            self.check_branch_name(b).await?;
        }
        for b in &stack.branches {
            self.set_local(&format!("branch.{b}.stackParent"), None)
                .await?;
        }
        Ok(())
    }

    /// Imports legacy settings without overwriting different git metadata. Validate everything
    /// before the first write; retries after an interrupted import accept identical links.
    /// Callers clear settings only after success, and never during a dry run.
    pub async fn migrate_stacks(&self, legacy: &[Stack]) -> Result<Vec<Stack>, GitError> {
        if legacy.is_empty() {
            return self.stacks().await;
        }
        let old = self.stack_parents().await?;
        let mut links = old.clone();
        for stack in legacy {
            stack.validate()?;
            for (head, parent) in stack.layers() {
                if links.get(&head).is_some_and(|p| p != &parent) {
                    return Err(GitError::Other(format!(
                        "stack parent for {head} differs from saved settings; settings kept"
                    )));
                }
                links.insert(head, parent);
            }
        }
        self.validate_stack_links(&links).await?;
        self.write_stack_links(&old, &links).await?;
        chains(&links)
    }

    async fn write_stack_links(
        &self,
        old: &BTreeMap<String, String>,
        links: &BTreeMap<String, String>,
    ) -> Result<(), GitError> {
        // Write new links first; a failure is surfaced and a legacy import remains retryable.
        for (head, parent) in links {
            if old.get(head) != Some(parent) {
                self.set_local(&format!("branch.{head}.stackParent"), Some(parent))
                    .await?;
            }
        }
        for head in old.keys().filter(|head| !links.contains_key(*head)) {
            self.set_local(&format!("branch.{head}.stackParent"), None)
                .await?;
        }
        Ok(())
    }

    /// The local branches between `base` and `top` (both ends' tips on one line), ordered into a
    /// stack, `top` included. `None` when they do not form a single chain.
    pub async fn detect_stack(&self, base: &str, top: &str) -> Result<Option<Stack>, GitError> {
        self.check_branch_name(base).await?;
        self.check_branch_name(top).await?;
        let out = self
            .git
            .run_async(
                [
                    "for-each-ref",
                    "--format=%(refname:strip=2)",
                    &format!("--merged=refs/heads/{top}"),
                    &format!("--no-merged=refs/heads/{base}"),
                    "refs/heads/",
                ],
                Mode::Background,
            )
            .await?;
        let mut counts = Vec::new();
        for b in String::from_utf8_lossy(&out)
            .lines()
            .filter(|l| !l.is_empty())
        {
            let n = self
                .git
                .run_async(
                    [
                        "rev-list",
                        "--count",
                        &format!("refs/heads/{base}..refs/heads/{b}"),
                        "--",
                    ],
                    Mode::Background,
                )
                .await?;
            let n = String::from_utf8_lossy(&n).trim().parse().unwrap_or(0);
            counts.push((b.to_string(), n));
        }
        let Some(stack) = order(base, counts) else {
            return Ok(None);
        };
        if stack.top() != Some(top) {
            return Ok(None);
        }
        // The base may have advanced since the stack branched off; only the layers must
        // still be ancestors of one another before the stack is rebased onto that base.
        for pair in stack.branches.windows(2) {
            let (parent, head) = (&pair[0], &pair[1]);
            match self
                .git
                .run_async(
                    [
                        "merge-base",
                        "--is-ancestor",
                        &format!("refs/heads/{parent}"),
                        &format!("refs/heads/{head}"),
                    ],
                    Mode::Background,
                )
                .await
            {
                Ok(_) => {}
                Err(GitError::Failed { code: Some(1), .. }) => return Ok(None),
                Err(e) => return Err(e),
            }
        }
        Ok(Some(stack))
    }

    /// Backs every branch up (N1c), checks out the top and replays the whole stack onto its base
    /// with `git rebase --update-refs`, so every lower branch moves with it. Stops, like any
    /// rebase, on conflicts.
    pub async fn rebase_stack(&self, stack: &Stack) -> Result<(), GitError> {
        stack.validate()?;
        self.validate_stack_links(&stack.layers().into_iter().collect())
            .await?;
        let Some(top) = stack.top() else {
            return Ok(());
        };
        for b in &stack.branches {
            self.backup("rebase-stack", b, b).await?;
        }
        self.git
            .run_async(["switch", "--quiet", top], Mode::User)
            .await?;
        self.git
            .run_async(
                ["rebase", "--update-refs", "--no-autosquash", &stack.base],
                Mode::User,
            )
            .await?;
        Ok(())
    }

    /// Pushes every branch of the stack to `remote` in one push, each with a lease (a rebased
    /// stack rewrites them), setting upstreams.
    pub async fn push_stack(&self, stack: &Stack, remote: &str) -> Result<(), GitError> {
        stack.validate()?;
        self.validate_stack_links(&stack.layers().into_iter().collect())
            .await?;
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
        self.git.run_async(args, Mode::User).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::capabilities::Capabilities;
    use crate::forge::fake::FakeForge;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};

    fn stack() -> Stack {
        Stack {
            base: "main".into(),
            branches: vec!["a".into(), "b".into(), "c".into()],
        }
    }

    #[test]
    fn config_parser_and_chain_validation() {
        let links =
            parse_parents(b"branch.Feature/a.stackparent\nmain\0branch.b.stackparent\nFeature/a\0")
                .unwrap();
        assert_eq!(
            chains(&links).unwrap(),
            vec![Stack {
                base: "main".into(),
                branches: vec!["Feature/a".into(), "b".into()]
            }]
        );
        assert!(parse_parents(b"branch.a.stackparent\nmain\0branch.a.stackparent\nb\0").is_err());
        assert!(parse_parents(b"broken\0").is_err());
        let independent =
            BTreeMap::from([("a".into(), "main".into()), ("b".into(), "main".into())]);
        assert_eq!(chains(&independent).unwrap().len(), 2);
        assert!(
            Stack {
                base: "main".into(),
                branches: vec!["a".into(), "b".into(), "a".into()]
            }
            .validate()
            .is_err()
        );
        assert!(
            chains(&BTreeMap::from([
                ("a".into(), "b".into()),
                ("b".into(), "a".into())
            ]))
            .is_err()
        );
        assert!(
            chains(&BTreeMap::from([
                ("a".into(), "main".into()),
                ("b".into(), "a".into()),
                ("c".into(), "a".into())
            ]))
            .is_err()
        );
    }

    fn metadata_repo() -> (tempfile::TempDir, Repo) {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        commit(tmp.path(), "base", "base\n");
        for name in ["a", "b", "c", "other"] {
            git(tmp.path(), &["branch", name]);
        }
        let repo = user_repo(tmp.path());
        (tmp, repo)
    }

    #[test]
    fn metadata_migration_is_idempotent_and_never_overwrites_a_conflict() {
        let (tmp, repo) = metadata_repo();
        let st = stack();
        // A previous interrupted migration already wrote its first link.
        repo.set_local("branch.a.stackParent", Some("main"))
            .wait()
            .unwrap();
        assert_eq!(
            repo.migrate_stacks(std::slice::from_ref(&st))
                .wait()
                .unwrap(),
            vec![st.clone()]
        );
        assert_eq!(
            repo.migrate_stacks(std::slice::from_ref(&st))
                .wait()
                .unwrap(),
            vec![st.clone()]
        );
        assert_eq!(repo.stacks().wait().unwrap(), vec![st.clone()]);
        assert_eq!(
            git(tmp.path(), &["config", "--local", "branch.b.stackParent"]).trim(),
            "a"
        );
        repo.set_local("branch.b.stackParent", Some("other"))
            .wait()
            .unwrap();
        assert!(repo.migrate_stacks(&[st]).wait().is_err());
        assert_eq!(
            git(tmp.path(), &["config", "--local", "branch.b.stackParent"]).trim(),
            "other"
        );
    }

    #[test]
    fn invalid_migration_writes_nothing_and_dry_run_keeps_config_untouched() {
        let (_tmp, mut repo) = metadata_repo();
        let invalid = Stack {
            base: "missing".into(),
            branches: vec!["a".into()],
        };
        assert!(repo.migrate_stacks(&[invalid]).wait().is_err());
        assert!(repo.stack_parents().wait().unwrap().is_empty());
        repo.git.dry_run = true;
        assert_eq!(
            repo.migrate_stacks(&[stack()]).wait().unwrap(),
            vec![stack()]
        );
        assert!(repo.stacks().wait().unwrap().is_empty());
        repo.forget_stack_chain(&stack()).wait().unwrap();
        let writes: Vec<_> = repo
            .git
            .log
            .snapshot()
            .into_iter()
            .filter(|e| !e.background)
            .collect();
        assert_eq!(writes.len(), 6);
        assert!(writes.iter().all(|e| e.dry_run));
    }

    #[test]
    fn branch_lifecycle_preserves_parent_links_and_protects_children() {
        let (_tmp, repo) = metadata_repo();
        repo.mark_stack(&stack()).wait().unwrap();
        repo.rename_branch("a", "Feature/a").wait().unwrap();
        let mut st = stack();
        st.branches[0] = "Feature/a".into();
        assert_eq!(repo.stacks().wait().unwrap(), vec![st.clone()]);
        repo.rename_branch("main", "trunk").wait().unwrap();
        st.base = "trunk".into();
        assert_eq!(repo.stacks().wait().unwrap(), vec![st.clone()]);
        assert!(repo.delete_branch("Feature/a", true).wait().is_err());
        repo.delete_branch("c", true).wait().unwrap();
        st.branches.pop();
        assert_eq!(repo.stacks().wait().unwrap(), vec![st]);
        repo.forget_stack("b").wait().unwrap();
        assert!(repo.stacks().wait().unwrap().is_empty());
    }

    #[test]
    fn missing_branch_or_duplicate_parent_is_reported() {
        let (tmp, repo) = metadata_repo();
        repo.mark_stack(&stack()).wait().unwrap();
        git(tmp.path(), &["branch", "-D", "a"]);
        assert!(repo.stacks().wait().is_err());
        git(
            tmp.path(),
            &[
                "config",
                "--local",
                "--add",
                "branch.b.stackParent",
                "other",
            ],
        );
        assert!(repo.stacks().wait().is_err());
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
        let got = open_change_requests(&f, &stack()).wait().unwrap();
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
        // A tag with the same name must not turn a local branch name into `heads/a`.
        git(&dir, &["tag", "a"]);
        let repo = user_repo(&dir);
        let s = repo.detect_stack("main", "b").wait().unwrap().unwrap();
        assert_eq!(s.branches, ["a", "b"]);
        repo.mark_stack(&s).wait().unwrap();
        assert_eq!(repo.stacks().wait().unwrap(), vec![s.clone()]);
        git(&dir, &["tag", "-d", "a"]);

        repo.rebase_stack(&s).wait().unwrap();
        // Both branches now sit on main's new commit, b still on a.
        let on_main = |b: &str| {
            git(&dir, &["merge-base", "--is-ancestor", "main", b]);
        };
        on_main("a");
        on_main("b");
        git(&dir, &["merge-base", "--is-ancestor", "a", "b"]);
        assert_eq!(repo.backups().wait().unwrap().len(), 2);

        git(
            &dir,
            &["remote", "add", "origin", &remote.to_string_lossy()],
        );
        repo.push_stack(&s, "origin").wait().unwrap();
        let heads = git(
            &remote,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
        );
        assert!(heads.contains('a') && heads.contains('b'), "{heads}");
    }
}
