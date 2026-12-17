//! Branch, tag and remote operations: checkout, create, rename, delete, upstream, tags, fetch,
//! pull, push and clone. Writes run in `Mode::User` (a background fetch is the one
//! `Mode::Background` network call); names are checked with `git check-ref-format` first, so a
//! name can never be read as an option.

use std::path::Path;

use serde::{Deserialize, Serialize};

use super::ops::MessageFile;
use super::repo::Repo;
use super::runner::Progress;
use super::{CommandLog, GitError, Mode, Runner};

/// How Pull integrates the upstream (remembered in settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PullMode {
    /// Fast-forward when possible, otherwise a merge commit (`git pull --no-rebase --ff`).
    #[default]
    FfIfPossible,
    /// Only fast-forward; fails when the branches have diverged (`git pull --ff-only`).
    FfOnly,
    /// Rebase local commits onto the upstream (`git pull --rebase`).
    Rebase,
}

impl PullMode {
    pub fn args(self) -> &'static [&'static str] {
        match self {
            PullMode::FfIfPossible => &["pull", "--progress", "--no-rebase", "--ff"],
            PullMode::FfOnly => &["pull", "--progress", "--ff-only"],
            PullMode::Rebase => &["pull", "--progress", "--rebase"],
        }
    }
}

/// `git branch -d` refused because the branch is not merged (ask, then `-D`).
pub fn is_unmerged_error(e: &GitError) -> bool {
    matches!(e, GitError::Failed { stderr, .. } if stderr.contains("not fully merged"))
}

/// `git pull --ff-only` refused because the branches have diverged.
pub fn is_diverged_error(e: &GitError) -> bool {
    matches!(e, GitError::Failed { stderr, .. }
        if stderr.contains("Not possible to fast-forward") || stderr.contains("Diverging branches"))
}

/// Where a branch is deleted: on this computer, on its remote, or both (maintainer,
/// 2026-12-16).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DeleteWhere {
    Local,
    Remote,
    Both,
}

impl DeleteWhere {
    pub fn local(self) -> bool {
        matches!(self, DeleteWhere::Local | DeleteWhere::Both)
    }

    pub fn remote(self) -> bool {
        matches!(self, DeleteWhere::Remote | DeleteWhere::Both)
    }

    /// The choice offered first: the place the branch exists, this computer when it is in both
    /// (the one that can be undone without the network).
    pub fn default_for(local: bool, remote: bool) -> Option<Self> {
        match (local, remote) {
            (true, _) => Some(DeleteWhere::Local),
            (false, true) => Some(DeleteWhere::Remote),
            (false, false) => None,
        }
    }

    /// The choices that make sense where the branch exists.
    pub fn choices(local: bool, remote: bool) -> Vec<Self> {
        match (local, remote) {
            (true, true) => vec![DeleteWhere::Local, DeleteWhere::Remote, DeleteWhere::Both],
            (true, false) => vec![DeleteWhere::Local],
            (false, true) => vec![DeleteWhere::Remote],
            (false, false) => Vec::new(),
        }
    }
}

/// What deleting a branch would touch, read before asking.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DeletePlan {
    pub name: String,
    /// A local branch of that name exists.
    pub local: bool,
    /// It is the branch checked out here (never deleted).
    pub checked_out: bool,
    /// Its copy on a remote: (remote, branch there). The upstream when set, else
    /// `<remote>/<name>` (origin first).
    pub remote: Option<(String, String)>,
}

/// A commit only the deleted branch holds: lost with it (but for the backup ref).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LostCommit {
    pub id: String,
    pub summary: String,
}

/// `git log` format for [`parse_lost`]: short id and subject, unit and record separators.
pub const LOST_FORMAT: &str = "--format=%h%x1f%s%x1e";

/// Parses `git log` printed with [`LOST_FORMAT`].
pub fn parse_lost(out: &[u8]) -> Vec<LostCommit> {
    String::from_utf8_lossy(out)
        .split('\x1e')
        .filter_map(|rec| {
            let rec = rec.trim_start_matches(['\n', '\r']);
            let (id, summary) = rec.split_once('\x1f')?;
            (!id.is_empty()).then(|| LostCommit {
                id: id.to_string(),
                summary: summary.trim_end().to_string(),
            })
        })
        .collect()
}

/// The arguments listing the commits deleting `plan`'s branch `which` way would leave on no
/// other branch, remote branch or tag (the copies being deleted excluded). Refs are named by
/// `--glob`, not `--all`, so another worktree's HEAD on the branch does not count as a keeper,
/// nor do the app's own backups.
pub fn lost_args(plan: &DeletePlan, which: DeleteWhere) -> Option<Vec<String>> {
    let mut tips = Vec::new();
    let mut not = Vec::new();
    if which.local() && plan.local {
        tips.push(format!("refs/heads/{}", plan.name));
        not.push(format!("--exclude=refs/heads/{}", plan.name));
    }
    if which.remote()
        && let Some((r, b)) = &plan.remote
    {
        tips.push(format!("refs/remotes/{r}/{b}"));
        not.push(format!("--exclude=refs/remotes/{r}/{b}"));
    }
    if tips.is_empty() {
        return None;
    }
    let mut a = vec!["log".to_string(), LOST_FORMAT.to_string()];
    a.extend(tips);
    a.push("--not".into());
    // `--exclude` applies to the next `--glob` only, so it is repeated before each.
    for glob in ["refs/heads/*", "refs/remotes/*", "refs/tags/*"] {
        a.extend(not.iter().cloned());
        a.push(format!("--glob={glob}"));
    }
    a.push("--".into());
    Some(a)
}
/// The local branch name a remote branch checks out as: the part after the remote.
pub fn local_name_for(remote_branch: &str, remotes: &[String]) -> Option<String> {
    super::refs::split_remote(remote_branch, remotes).map(|(_, b)| b.to_string())
}

/// The folder a clone of `url` goes into by default: its last path part without `.git`.
pub fn clone_folder_name(url: &str) -> Option<String> {
    let trimmed = url.trim().trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\', ':']).next()?;
    let name = last.strip_suffix(".git").unwrap_or(last);
    (!name.is_empty()).then(|| name.to_string())
}

/// Where a clone of `url` saved in `folder` lands: `folder` itself when it is missing or empty,
/// else a new folder named after the repository inside it (shown live in the clone dialog).
pub fn clone_target(url: &str, folder: &Path) -> std::path::PathBuf {
    let busy = folder.read_dir().is_ok_and(|mut d| d.next().is_some());
    match clone_folder_name(url) {
        Some(name) if busy => folder.join(name),
        _ => folder.to_path_buf(),
    }
}

impl Repo {
    async fn user(&self, args: Vec<String>) -> Result<(), GitError> {
        self.git.run_async(args, Mode::User).await.map(|_| ())
    }

    /// Checks a branch name with `git check-ref-format --branch`.
    pub async fn check_branch_name(&self, name: &str) -> Result<(), GitError> {
        if name.starts_with('-') || name.is_empty() {
            return Err(GitError::Other(format!(
                "{name:?} is not a valid branch name"
            )));
        }
        self.git
            .run_async(["check-ref-format", "--branch", name], Mode::Background)
            .await
            .map(|_| ())
            .map_err(|_| GitError::Other(format!("{name:?} is not a valid branch name")))
    }

    /// Checks a tag name with `git check-ref-format refs/tags/<name>`.
    pub async fn check_tag_name(&self, name: &str) -> Result<(), GitError> {
        if name.starts_with('-') || name.is_empty() {
            return Err(GitError::Other(format!("{name:?} is not a valid tag name")));
        }
        self.git
            .run_async(
                ["check-ref-format".to_string(), format!("refs/tags/{name}")],
                Mode::Background,
            )
            .await
            .map(|_| ())
            .map_err(|_| GitError::Other(format!("{name:?} is not a valid tag name")))
    }

    async fn branch_exists(&self, name: &str) -> bool {
        self.git
            .run_async(
                [
                    "rev-parse".to_string(),
                    "--verify".into(),
                    "--quiet".into(),
                    format!("refs/heads/{name}"),
                ],
                Mode::Background,
            )
            .await
            .is_ok()
    }

    /// Switches to a local branch.
    pub async fn checkout_branch(&self, name: &str) -> Result<(), GitError> {
        self.check_branch_name(name).await?;
        self.user(vec!["switch".into(), name.into()]).await
    }

    /// Explicitly switch before integrating two other branches. Refuse dirty work rather than
    /// carrying edits to a different branch. git itself refuses a branch held in another worktree.
    async fn checkout_for_integration(&self, branch: &str, other: &str) -> Result<(), GitError> {
        self.check_branch_name(branch).await?;
        self.check_branch_name(other).await?;
        if !self.branch_exists(branch).await || !self.branch_exists(other).await {
            return Err(GitError::Other("both branches must exist locally".into()));
        }
        let status = self.status().await?;
        if !status.files.is_empty()
            || !status.dirty_submodules.is_empty()
            || self.in_progress().await?.is_some()
        {
            return Err(GitError::Other(
                "finish the current work before switching branches".into(),
            ));
        }
        self.checkout_branch(branch).await
    }

    pub async fn checkout_and_merge(&self, branch: &str, from: &str) -> Result<(), GitError> {
        self.checkout_for_integration(branch, from).await?;
        self.merge(from).await
    }

    pub async fn checkout_and_rebase(&self, branch: &str, onto: &str) -> Result<(), GitError> {
        self.checkout_for_integration(branch, onto).await?;
        self.rebase_onto(onto).await
    }

    /// Checks out a remote branch: switches to the local branch of the same name if there is
    /// one, otherwise creates it tracking the remote branch.
    pub async fn checkout_remote(&self, remote_branch: &str, local: &str) -> Result<(), GitError> {
        self.check_branch_name(local).await?;
        if self.branch_exists(local).await {
            return self.user(vec!["switch".into(), local.into()]).await;
        }
        self.user(vec![
            "switch".into(),
            "-c".into(),
            local.into(),
            "--track".into(),
            format!("refs/remotes/{remote_branch}"),
        ])
        .await
    }

    /// How the local branch `local` stands against `remote_branch` (`origin/main`), for a
    /// double-click on the remote branch.
    pub async fn remote_checkout_plan(
        &self,
        remote_branch: &str,
        local: &str,
    ) -> Result<RemoteCheckout, GitError> {
        self.check_branch_name(local).await?;
        if !self.branch_exists(local).await {
            return Ok(RemoteCheckout::Create);
        }
        let out = self
            .git
            .run_async(
                [
                    "rev-list",
                    "--left-right",
                    "--count",
                    &format!("refs/heads/{local}...refs/remotes/{remote_branch}"),
                    "--",
                ],
                Mode::Background,
            )
            .await?;
        Ok(RemoteCheckout::from_counts(&String::from_utf8_lossy(&out)))
    }

    /// Whether the working tree has changes to tracked files (untracked files never block).
    pub async fn has_tracked_changes(&self) -> Result<bool, GitError> {
        Ok(self.status().await?.files.iter().any(|f| {
            f.is_staged() || (f.is_unstaged() && f.state != super::status::FileState::Untracked)
        }))
    }

    /// Checks out `local` and fast-forwards it to `remote_branch` (it is only behind).
    pub async fn checkout_and_fast_forward(
        &self,
        remote_branch: &str,
        local: &str,
    ) -> Result<(), GitError> {
        self.check_branch_name(local).await?;
        self.user(vec!["switch".into(), local.into()]).await?;
        self.user(vec![
            "merge".into(),
            "--ff-only".into(),
            format!("refs/remotes/{remote_branch}"),
        ])
        .await
    }

    /// Points `local` at `remote_branch` and checks it out, after a backup ref of where it was
    /// (its own commits stay reachable from the backup). Refused with tracked changes.
    pub async fn reset_branch_to_remote(
        &self,
        remote_branch: &str,
        local: &str,
    ) -> Result<(), GitError> {
        self.check_branch_name(local).await?;
        if self.has_tracked_changes().await? {
            return Err(GitError::Other(
                "commit or stash your changes before resetting the branch".into(),
            ));
        }
        self.backup("reset-to-remote", &format!("refs/heads/{local}"), local)
            .await?;
        self.user(vec![
            "switch".into(),
            "-C".into(),
            local.into(),
            format!("refs/remotes/{remote_branch}"),
        ])
        .await
    }

    /// Checks out a commit with a detached HEAD.
    pub async fn checkout_detached(&self, commit: &str) -> Result<(), GitError> {
        self.user(vec!["switch".into(), "--detach".into(), commit.into()])
            .await
    }

    /// Creates a branch at `at` (a commit id or `HEAD`), switching to it when `checkout`.
    pub async fn create_branch(
        &self,
        name: &str,
        at: &str,
        checkout: bool,
    ) -> Result<(), GitError> {
        self.check_branch_name(name).await?;
        if checkout {
            self.user(vec!["switch".into(), "-c".into(), name.into(), at.into()])
                .await
        } else {
            self.user(vec!["branch".into(), name.into(), at.into()])
                .await
        }
    }

    pub async fn rename_branch(&self, old: &str, new: &str) -> Result<(), GitError> {
        self.check_branch_name(old).await?;
        self.check_branch_name(new).await?;
        let links = self.stack_parents().await?;
        self.user(vec!["branch".into(), "-m".into(), old.into(), new.into()])
            .await?;
        // git moves the renamed branch's own section; references from children are values.
        for (head, parent) in links {
            if parent == old {
                let head = if head == old { new } else { &head };
                self.set_local(&format!("branch.{head}.stackParent"), Some(new))
                    .await?;
            }
        }
        Ok(())
    }

    /// `git branch -d`, or `-D` when `force` (after the user confirmed an unmerged delete).
    pub async fn delete_branch(&self, name: &str, force: bool) -> Result<(), GitError> {
        self.check_branch_name(name).await?;
        if self
            .stack_parents()
            .await?
            .values()
            .any(|parent| parent == name)
        {
            return Err(GitError::Other(format!(
                "{name} is a stack parent; forget its stack before deleting it"
            )));
        }
        let flag = if force { "-D" } else { "-d" };
        self.backup("delete-branch", &format!("refs/heads/{name}"), name)
            .await?;
        self.user(vec!["branch".into(), flag.into(), name.into()])
            .await
    }

    /// Deletes a branch on a remote (`git push <remote> --delete <branch>`).
    pub async fn delete_remote_branch(
        &self,
        remote: &str,
        branch: &str,
        progress: &Progress,
    ) -> Result<(), GitError> {
        self.backup(
            "delete-remote-branch",
            &format!("refs/remotes/{remote}/{branch}"),
            &format!("remotes/{remote}/{branch}"),
        )
        .await?;
        self.git
            .run_streaming_async(
                [
                    "push".to_string(),
                    "--progress".into(),
                    remote.into(),
                    "--delete".into(),
                    format!("refs/heads/{branch}"),
                ],
                Mode::User,
                progress,
            )
            .await
            .map(|_| ())
    }

    /// What deleting branch `name` would touch. `remote` names the remote copy (a remote row's
    /// `origin/x`); else it is the upstream, or `<remote>/<name>` with origin first.
    pub async fn delete_plan(
        &self,
        name: &str,
        remote: Option<(&str, &str)>,
    ) -> Result<DeletePlan, GitError> {
        self.check_branch_name(name).await?;
        let refs = self.refs().await?;
        let remotes = self.remotes().await?;
        let local = refs
            .iter()
            .find(|r| r.kind == super::refs::RefKind::Branch && r.name == name);
        let exists = |full: &str| {
            refs.iter()
                .any(|r| r.kind == super::refs::RefKind::Remote && r.name == full)
        };
        let pair = |full: &str| {
            super::refs::split_remote(full, &remotes).map(|(r, b)| (r.to_string(), b.to_string()))
        };
        let remote = match remote {
            Some((r, b)) => exists(&format!("{r}/{b}")).then(|| (r.to_string(), b.to_string())),
            None => local
                .and_then(|l| l.upstream.clone())
                .filter(|u| exists(u))
                .and_then(|u| pair(&u))
                .or_else(|| {
                    let mut order: Vec<&String> =
                        remotes.iter().filter(|r| *r == "origin").collect();
                    order.extend(remotes.iter().filter(|r| *r != "origin"));
                    order
                        .into_iter()
                        .find(|r| exists(&format!("{r}/{name}")))
                        .map(|r| (r.clone(), name.to_string()))
                }),
        };
        Ok(DeletePlan {
            name: name.to_string(),
            local: local.is_some(),
            checked_out: local.is_some_and(|l| l.is_head),
            remote,
        })
    }

    /// The commits deleting `plan`'s branch `which` way would leave on no other ref.
    pub async fn lost_commits(
        &self,
        plan: &DeletePlan,
        which: DeleteWhere,
    ) -> Result<Vec<LostCommit>, GitError> {
        match lost_args(plan, which) {
            Some(a) => Ok(parse_lost(&self.git.run_async(a, Mode::Background).await?)),
            None => Ok(Vec::new()),
        }
    }

    /// Deletes `plan`'s branch here (`git branch -d`, `-D` when `force`), on its remote (`git
    /// push <remote> --delete`), or both, each after a backup ref. Refuses the branch checked
    /// out here and a place the branch is not.
    pub async fn delete_branch_in(
        &self,
        plan: &DeletePlan,
        which: DeleteWhere,
        force: bool,
        progress: &Progress,
    ) -> Result<(), GitError> {
        let name = &plan.name;
        if which.local() && plan.checked_out {
            return Err(GitError::Other(format!(
                "{name} is the branch checked out here; switch to another branch first"
            )));
        }
        if which.local() && !plan.local {
            return Err(GitError::Other(format!("there is no local branch {name}")));
        }
        let remote = match (&plan.remote, which.remote()) {
            (Some(r), true) => Some(r),
            (None, true) => {
                return Err(GitError::Other(format!("{name} is not on a remote")));
            }
            (_, false) => None,
        };
        if which.local() {
            self.delete_branch(name, force).await?;
        }
        if let Some((r, b)) = remote {
            self.delete_remote_branch(r, b, progress).await?;
        }
        Ok(())
    }
    /// Adds a remote `name` at `url` (`git remote add -- <name> <url>`), the user's git writing
    /// the config.
    pub async fn add_remote(&self, name: &str, url: &str) -> Result<(), GitError> {
        self.user(vec![
            "remote".into(),
            "add".into(),
            "--".into(),
            name.into(),
            url.into(),
        ])
        .await
    }

    /// Points remote `name` at `url` (`git remote set-url -- <name> <url>`).
    pub async fn set_remote_url(&self, name: &str, url: &str) -> Result<(), GitError> {
        self.user(vec![
            "remote".into(),
            "set-url".into(),
            "--".into(),
            name.into(),
            url.into(),
        ])
        .await
    }

    /// Removes remote `name` and its remote branches (`git remote remove -- <name>`).
    pub async fn remove_remote(&self, name: &str) -> Result<(), GitError> {
        self.user(vec![
            "remote".into(),
            "remove".into(),
            "--".into(),
            name.into(),
        ])
        .await
    }

    /// Sets `branch` to track `upstream` (`origin/main`).
    pub async fn set_upstream(&self, branch: &str, upstream: &str) -> Result<(), GitError> {
        self.user(vec![
            "branch".into(),
            format!("--set-upstream-to={upstream}"),
            branch.into(),
        ])
        .await
    }

    /// A lightweight tag, or an annotated one when `message` is given (through `-F <file>`).
    pub async fn create_tag(
        &self,
        name: &str,
        at: &str,
        message: Option<&str>,
    ) -> Result<(), GitError> {
        self.check_tag_name(name).await?;
        match message {
            None => self.user(vec!["tag".into(), name.into(), at.into()]).await,
            Some(m) => {
                let file = MessageFile::new(m).map_err(|e| GitError::Other(e.to_string()))?;
                self.user(vec![
                    "tag".into(),
                    "-a".into(),
                    name.into(),
                    "-F".into(),
                    file.path.to_string_lossy().into_owned(),
                    at.into(),
                ])
                .await
            }
        }
    }

    pub async fn delete_tag(&self, name: &str) -> Result<(), GitError> {
        self.user(vec!["tag".into(), "-d".into(), name.into()])
            .await
    }

    pub async fn push_tag(
        &self,
        remote: &str,
        name: &str,
        progress: &Progress,
    ) -> Result<(), GitError> {
        self.git
            .run_streaming_async(
                [
                    "push".to_string(),
                    "--progress".into(),
                    remote.into(),
                    format!("refs/tags/{name}"),
                ],
                Mode::User,
                progress,
            )
            .await
            .map(|_| ())
    }

    /// The configured remotes (`git remote`, one name per line).
    pub async fn remotes(&self) -> Result<Vec<String>, GitError> {
        let out = self.git.run_async(["remote"], Mode::Background).await?;
        Ok(String::from_utf8_lossy(&out)
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect())
    }

    /// The tag names `remote` has (`git ls-remote --tags`), read in `Mode::Background` so it never
    /// prompts; run after a fetch, never on a timer of its own.
    pub async fn remote_tags(
        &self,
        remote: &str,
    ) -> Result<std::collections::HashSet<String>, GitError> {
        let out = self
            .git
            .run_async(["ls-remote", "--tags", "--", remote], Mode::Background)
            .await?;
        Ok(super::refs::parse_ls_remote_tags(&out))
    }

    /// Each remote's fetch URL, from `git config -z --get-regexp` (`remote.<name>.url`).
    pub async fn remote_urls(&self) -> Result<Vec<(String, String)>, GitError> {
        // Exit 1 means no remote has a URL.
        let out = self
            .git
            .run_accepting_with_input_async(
                ["config", "-z", "--get-regexp", r"^remote\..*\.url$"],
                Mode::Background,
                None,
                &[0, 1],
            )
            .await?;
        Ok(parse_remote_urls(&out))
    }

    /// Every remote's name and URL and the URL rewrites, in one config read ([`RemoteConfig`]).
    pub async fn remote_config(&self) -> Result<RemoteConfig, GitError> {
        // Exit 1 means no key matched: no remotes.
        let out = self
            .git
            .run_accepting_with_input_async(RemoteConfig::ARGS, Mode::Background, None, &[0, 1])
            .await?;
        Ok(RemoteConfig::parse(&out))
    }

    /// `origin` when there is one, otherwise the first remote.
    pub async fn default_remote(&self) -> Result<String, GitError> {
        let remotes = self.remotes().await?;
        remotes
            .iter()
            .find(|r| *r == "origin")
            .or(remotes.first())
            .cloned()
            .ok_or_else(|| GitError::Other("this repository has no remote".into()))
    }

    /// Fetches every remote and prunes deleted remote branches. The timer's background fetch
    /// uses `Mode::Background` (no prompts, no optional locks); the toolbar's uses `Mode::User`.
    pub async fn fetch_all(&self, mode: Mode, progress: &Progress) -> Result<(), GitError> {
        self.git
            .run_streaming_async(["fetch", "--all", "--prune", "--progress"], mode, progress)
            .await
            .map(|_| ())
    }

    pub async fn pull(&self, how: PullMode, progress: &Progress) -> Result<(), GitError> {
        self.git
            .run_streaming_async(how.args().iter().copied(), Mode::User, progress)
            .await
            .map(|_| ())
    }

    /// Pushes the current branch, setting an upstream on the default remote when there is none.
    /// `force` is always `--force-with-lease --force-if-includes`, never a plain `--force`: the
    /// push is refused when the remote moved since the last fetch, and also when a fetch brought
    /// in remote commits the branch never included (so a background fetch cannot arm the lease).
    #[cfg(test)]
    pub fn push_branch(
        &self,
        has_upstream: bool,
        force: bool,
        progress: &Progress,
    ) -> Result<(), GitError> {
        smol::block_on(self.push_branch_with(has_upstream, force, false, progress))
    }

    /// As [`Repo::push_branch`]; `skip_hooks` adds `--no-verify` (the pre-push hook does not run).
    pub async fn push_branch_with(
        &self,
        has_upstream: bool,
        force: bool,
        skip_hooks: bool,
        progress: &Progress,
    ) -> Result<(), GitError> {
        let mut args: Vec<String> = vec!["push".into(), "--progress".into()];
        if skip_hooks {
            args.push("--no-verify".into());
        }
        if force {
            // What the remote branch held at the last fetch: the commits a force-push replaces.
            if let Ok(up) = self
                .git
                .run_async(
                    [
                        "rev-parse",
                        "--abbrev-ref",
                        "--symbolic-full-name",
                        "@{upstream}",
                    ],
                    Mode::Background,
                )
                .await
            {
                let up = String::from_utf8_lossy(&up).trim().to_string();
                self.backup("force-push", "@{upstream}", &format!("remotes/{up}"))
                    .await?;
            }
            args.push("--force-with-lease".into());
            args.push("--force-if-includes".into());
        }
        if !has_upstream {
            args.extend(["-u".into(), self.default_remote().await?, "HEAD".into()]);
        }
        self.git
            .run_streaming_async(args, Mode::User, progress)
            .await
            .map(|_| ())
    }
}

/// Reads `git config -z --get-regexp` output (`remote.<name>.url\n<url>\0`) into (name, url).
pub fn parse_remote_urls(bytes: &[u8]) -> Vec<(String, String)> {
    String::from_utf8_lossy(bytes)
        .split('\0')
        .filter_map(|entry| entry.split_once('\n'))
        .filter_map(|(key, url)| {
            let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
            Some((name.to_string(), url.to_string()))
        })
        .collect()
}

/// The remotes as one config read gives them (`git config -z --get-regexp` of every `remote.*` key
/// and every `url.*.insteadof`): the remote names in config order, each remote's URL as written,
/// and the `insteadOf` rewrites git applies before using a URL.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteConfig {
    pub names: Vec<String>,
    pub urls: Vec<(String, String)>,
    /// `(base, prefix)`: a URL starting with `prefix` is used as `base` plus the rest.
    pub instead_of: Vec<(String, String)>,
}

impl RemoteConfig {
    /// The argv: one process instead of `git remote`, the URL read and `git remote get-url`.
    pub const ARGS: [&'static str; 4] = [
        "config",
        "-z",
        "--get-regexp",
        r"^(remote\..+\..+|url\..+\.insteadof)$",
    ];

    /// Parses the `-z` output: entries end in NUL, each `key\nvalue` (a key with no value has no
    /// newline). Keys come lowercased in their first and last parts, as git prints them.
    pub fn parse(bytes: &[u8]) -> Self {
        let mut c = Self::default();
        for entry in String::from_utf8_lossy(bytes).split('\0') {
            let (key, value) = entry.split_once('\n').unwrap_or((entry, ""));
            if let Some(rest) = key.strip_prefix("remote.") {
                let Some((name, var)) = rest.rsplit_once('.') else {
                    continue;
                };
                if !c.names.iter().any(|n| n == name) {
                    c.names.push(name.to_string());
                }
                if var == "url" && !c.urls.iter().any(|(n, _)| n == name) {
                    c.urls.push((name.to_string(), value.to_string()));
                }
            } else if let Some(base) = key
                .strip_prefix("url.")
                .and_then(|k| k.strip_suffix(".insteadof"))
            {
                c.instead_of.push((base.to_string(), value.to_string()));
            }
        }
        c
    }

    /// `url` as git uses it: the longest matching `insteadOf` prefix replaced by its base.
    pub fn rewrite(&self, url: &str) -> String {
        self.instead_of
            .iter()
            .filter(|(_, prefix)| url.starts_with(prefix.as_str()))
            .max_by_key(|(_, prefix)| prefix.len())
            .map(|(base, prefix)| format!("{base}{}", &url[prefix.len()..]))
            .unwrap_or_else(|| url.to_string())
    }

    /// The URL `git remote get-url <name>` prints: the first configured URL, rewritten.
    pub fn url(&self, name: &str) -> Option<String> {
        self.urls
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, u)| self.rewrite(u))
    }
}

/// Clones `url` into `dest` (which must not exist or be empty), from its parent folder.
pub async fn clone(
    git: &Path,
    url: &str,
    dest: &Path,
    log: &CommandLog,
    progress: &Progress,
) -> Result<(), GitError> {
    clone_with(git, url, dest, Default::default(), log, progress).await
}

/// [`clone`], with a partial clone or a sparse start when asked (N3c).
pub async fn clone_with(
    git: &Path,
    url: &str,
    dest: &Path,
    opts: super::large::CloneOptions,
    log: &CommandLog,
    progress: &Progress,
) -> Result<(), GitError> {
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| GitError::Other(format!("{} has no parent folder", dest.display())))?;
    std::fs::create_dir_all(parent).map_err(|e| GitError::Other(e.to_string()))?;
    let runner = Runner::new(git, parent, log.clone());
    runner
        .run_streaming_async(
            ["clone", "--progress"]
                .into_iter()
                .chain(opts.args())
                .map(std::ffi::OsString::from)
                .chain([
                    "--".into(),
                    std::ffi::OsString::from(url),
                    dest.as_os_str().to_owned(),
                ])
                .collect::<Vec<_>>(),
            Mode::User,
            progress,
        )
        .await
        .map(|_| ())
}

/// What double-clicking a remote branch does, by how its local branch stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RemoteCheckout {
    /// No local branch: create one tracking the remote and check it out.
    Create,
    /// The same commit: just check it out.
    Same,
    /// Only behind: check out and fast-forward.
    FastForward,
    /// Ahead (and maybe behind): ask before anything is moved.
    Diverged { ahead: usize, behind: usize },
}

impl RemoteCheckout {
    /// Reads `git rev-list --left-right --count local...remote` (`<ahead>\t<behind>`).
    pub fn from_counts(out: &str) -> Self {
        let mut n = out
            .split_whitespace()
            .map(|t| t.parse::<usize>().unwrap_or(0));
        let (ahead, behind) = (n.next().unwrap_or(0), n.next().unwrap_or(0));
        match (ahead, behind) {
            (0, 0) => RemoteCheckout::Same,
            (0, _) => RemoteCheckout::FastForward,
            _ => RemoteCheckout::Diverged { ahead, behind },
        }
    }
}

/// The first branch name a new repository gets: the user's `init.defaultBranch`, else `main`.
pub async fn default_initial_branch(git: &Path, log: &CommandLog) -> String {
    let runner = Runner::new(git, std::env::temp_dir(), log.clone());
    runner
        .run_async(["config", "--get", "init.defaultBranch"], Mode::Background)
        .await
        .ok()
        .map(|out| String::from_utf8_lossy(&out).trim().to_string())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "main".to_string())
}

/// Whether `dir` holds anything besides a `.git` folder (a first commit is then offered).
pub fn has_files(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|entries| entries.flatten().any(|e| e.file_name() != ".git"))
        .unwrap_or(false)
}

/// Makes `dir` (created when missing) a new repository on `branch`, with the user's `git init`.
pub async fn init_repo(
    git: &Path,
    dir: &Path,
    branch: &str,
    log: &CommandLog,
) -> Result<(), GitError> {
    let branch = branch.trim();
    if branch.is_empty() || branch.starts_with('-') {
        return Err(GitError::Other(format!("{branch:?} is not a branch name")));
    }
    // Never a repository inside another one (a home folder that is itself a repository, say):
    // `git init` there would quietly nest, and the outer one would see it as untracked files.
    // A folder still to be made is checked from its nearest existing parent. A folder the
    // enclosing repository ignores is allowed (maintainer's decision, 2026-12-16): the outer
    // one never sees it, so nothing nests visibly. `git check-ignore` works for a path that
    // does not exist yet.
    let probe = dir.ancestors().find(|a| a.is_dir());
    if let Some(probe) = probe
        && let Ok(out) = Runner::new(git, probe, log.clone())
            .run_async(["rev-parse", "--show-toplevel"], Mode::Background)
            .await
    {
        let top = String::from_utf8_lossy(&out).trim().to_string();
        let target = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
        let ignored = Runner::new(git, Path::new(&top), log.clone())
            .run_async(
                vec![
                    "check-ignore".to_string(),
                    "-q".to_string(),
                    "--".to_string(),
                    target.to_string_lossy().into_owned(),
                ],
                Mode::Background,
            )
            .await
            .is_ok();
        if !ignored {
            return Err(GitError::Other(format!(
                "{} is already inside the repository at {top}. Choose a folder outside it.",
                dir.display()
            )));
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| GitError::Other(e.to_string()))?;
    Runner::new(git, dir, log.clone())
        .run_async(["init", "-b", branch], Mode::User)
        .await
        .map(|_| ())
}

/// The first commit of a new repository: every file in it, with `message`.
pub async fn first_commit(
    git: &Path,
    dir: &Path,
    message: &str,
    log: &CommandLog,
) -> Result<(), GitError> {
    let runner = Runner::new(git, dir, log.clone());
    runner
        .run_async(["add", "--all", "--", "."], Mode::User)
        .await?;
    let file = MessageFile::new(message).map_err(|e| GitError::Other(e.to_string()))?;
    runner
        .run_async(
            vec![
                "commit".to_string(),
                "-F".to_string(),
                file.path.to_string_lossy().into_owned(),
            ],
            Mode::User,
        )
        .await
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::refs::RefKind;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn remote_config_parses_names_urls_and_rewrites() {
        let out = b"remote.origin.url\nhttps://github.com/a/b.git\0remote.origin.fetch\n+refs/heads/*:refs/remotes/origin/*\0remote.my.fork.pushurl\ngh:me/b\0url.https://github.com/.insteadof\ngh:\0url.https://github.com/org/.insteadof\ngh:org/\0";
        let c = RemoteConfig::parse(out);
        assert_eq!(c.names, ["origin", "my.fork"]);
        assert_eq!(
            c.urls,
            [("origin".into(), "https://github.com/a/b.git".into())]
        );
        assert_eq!(c.rewrite("gh:me/x"), "https://github.com/me/x");
        assert_eq!(
            c.rewrite("gh:org/x"),
            "https://github.com/org/x",
            "longest prefix"
        );
        assert_eq!(c.rewrite("ssh://h/x"), "ssh://h/x");
        assert_eq!(c.url("my.fork"), None);
        assert_eq!(RemoteConfig::parse(b""), RemoteConfig::default());
    }

    #[test]
    fn remote_config_agrees_with_git_remote_and_get_url() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let repo = user_repo(tmp.path());
        assert_eq!(
            repo.remote_config().wait().unwrap(),
            RemoteConfig::default()
        );
        git(tmp.path(), &["remote", "add", "origin", "gh:a/b"]);
        git(
            tmp.path(),
            &["remote", "add", "up.stream", "https://example.invalid/x"],
        );
        git(
            tmp.path(),
            &["config", "url.https://github.com/.insteadOf", "gh:"],
        );
        let c = repo.remote_config().wait().unwrap();
        assert_eq!(c.names, repo.remotes().wait().unwrap());
        for name in ["origin", "up.stream"] {
            assert_eq!(
                c.url(name).unwrap(),
                git(tmp.path(), &["remote", "get-url", name]).trim()
            );
        }
    }

    #[test]
    fn a_remote_branch_double_click_follows_how_the_local_branch_stands() {
        assert_eq!(RemoteCheckout::from_counts("0\t0\n"), RemoteCheckout::Same);
        assert_eq!(
            RemoteCheckout::from_counts("0\t3\n"),
            RemoteCheckout::FastForward
        );
        assert_eq!(
            RemoteCheckout::from_counts("2\t1\n"),
            RemoteCheckout::Diverged {
                ahead: 2,
                behind: 1
            }
        );
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        commit(tmp.path(), "f", "one");
        let repo = user_repo(tmp.path());
        git(
            &repo.root,
            &["update-ref", "refs/remotes/origin/main", "HEAD"],
        );
        assert_eq!(
            repo.remote_checkout_plan("origin/main", "main")
                .wait()
                .unwrap(),
            RemoteCheckout::Same
        );
        assert_eq!(
            repo.remote_checkout_plan("origin/main", "fresh")
                .wait()
                .unwrap(),
            RemoteCheckout::Create
        );
        commit(&repo.root, "n", "local");
        assert!(matches!(
            repo.remote_checkout_plan("origin/main", "main")
                .wait()
                .unwrap(),
            RemoteCheckout::Diverged { ahead: 1, .. }
        ));
        repo.reset_branch_to_remote("origin/main", "main")
            .wait()
            .unwrap();
        assert_eq!(
            repo.remote_checkout_plan("origin/main", "main")
                .wait()
                .unwrap(),
            RemoteCheckout::Same
        );
        assert!(!repo.backups().wait().unwrap().is_empty(), "a backup first");
    }

    #[test]
    fn a_new_repository_starts_on_the_chosen_branch_and_can_commit_its_files() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("fresh");
        let log = CommandLog::default();
        let g = Path::new("git");
        assert!(
            init_repo(g, &dir, "-x", &log).wait().is_err(),
            "no option for a name"
        );
        // A temp folder inside a repository (a home folder kept in git) that does not ignore it
        // must be refused, folder missing or not; the rest needs a temp folder outside any
        // repository, or one the enclosing repository ignores.
        let outer = std::process::Command::new("git")
            .args(["rev-parse", "--show-toplevel"])
            .current_dir(tmp.path())
            .output()
            .unwrap();
        let outer_ignores = std::process::Command::new("git")
            .args(["check-ignore", "-q", "--"])
            .arg(&dir)
            .current_dir(tmp.path())
            .status()
            .unwrap()
            .success();
        if outer.status.success() && !outer_ignores {
            assert!(init_repo(g, &dir, "trunk", &log).wait().is_err());
            assert!(!dir.exists());
            return;
        }
        init_repo(g, &dir, "trunk", &log).wait().unwrap();
        assert!(!has_files(&dir), "only .git so far");
        assert_eq!(
            git(&dir, &["symbolic-ref", "--short", "HEAD"]).trim(),
            "trunk"
        );
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        assert!(has_files(&dir));
        git(&dir, &["config", "user.name", "T"]);
        git(&dir, &["config", "user.email", "t@example.com"]);
        first_commit(g, &dir, "Initial commit", &log)
            .wait()
            .unwrap();
        assert_eq!(git(&dir, &["log", "--format=%s"]).trim(), "Initial commit");
        assert!(!default_initial_branch(g, &log).wait().is_empty());
        let inner = dir.join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        assert!(
            init_repo(g, &inner, "main", &log).wait().is_err(),
            "never a repository inside another"
        );
        assert!(!inner.join(".git").exists());
        let missing = dir.join("not-yet").join("deeper");
        assert!(
            init_repo(g, &missing, "main", &log).wait().is_err(),
            "a folder still to be made inside a repository is refused too"
        );
        assert!(!missing.exists());
        // A folder the enclosing repository ignores is allowed, existing or not.
        std::fs::write(dir.join(".gitignore"), "vendor/\nscratch/\n").unwrap();
        let ignored = dir.join("vendor");
        std::fs::create_dir_all(&ignored).unwrap();
        init_repo(g, &ignored, "main", &log).wait().unwrap();
        assert!(ignored.join(".git").exists());
        let ignored_missing = dir.join("scratch").join("tool");
        init_repo(g, &ignored_missing, "main", &log).wait().unwrap();
        assert!(ignored_missing.join(".git").exists());
        let not_ignored = dir.join("src");
        assert!(init_repo(g, &not_ignored, "main", &log).wait().is_err());
        assert!(!not_ignored.exists());
    }

    #[test]
    fn clone_target_adds_the_name_only_inside_a_busy_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let empty = tmp.path().join("empty");
        std::fs::create_dir(&empty).unwrap();
        std::fs::write(tmp.path().join("x.txt"), "x").unwrap();
        let url = "https://github.com/o/tool.git";
        assert_eq!(clone_target(url, tmp.path()), tmp.path().join("tool"));
        assert_eq!(clone_target(url, &empty), empty);
        assert_eq!(
            clone_target(url, &tmp.path().join("new")),
            tmp.path().join("new")
        );
        assert_eq!(clone_target("", tmp.path()), tmp.path());
    }

    fn commit(dir: &Path, file: &str, text: &str) {
        std::fs::write(dir.join(file), text).unwrap();
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "-m", text]);
    }

    /// A work repo with one commit on `main`, pushed to a bare `remote.git` as `origin`.
    fn with_remote(tmp: &Path) -> (std::path::PathBuf, std::path::PathBuf, Repo) {
        let dir = tmp.join("work");
        let remote = tmp.join("remote.git");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        git(tmp, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
        commit(&dir, "f", "one");
        git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
        let repo = user_repo(&dir);
        repo.push_branch(false, false, &Progress::default())
            .unwrap();
        (dir, remote, repo)
    }

    /// The Worktrees view's Remove, end to end: the same calls the view and the right-click menu
    /// make (`remove_refusal`, `remove_worktree`, then the offered branch delete through
    /// `delete_plan` and `delete_branch_in`), once per way of deleting the branch.
    #[test]
    fn removing_a_worktree_then_its_branch_local_remote_or_both() {
        for which in [DeleteWhere::Local, DeleteWhere::Remote, DeleteWhere::Both] {
            let tmp = tempfile::tempdir().unwrap();
            let (dir, remote, repo) = with_remote(tmp.path());
            let wt = tmp.path().join("wt-feat");
            git(&dir, &["branch", "feat"]);
            git(&dir, &["push", "-q", "-u", "origin", "feat"]);
            git(
                &dir,
                &["worktree", "add", "-q", wt.to_str().unwrap(), "feat"],
            );
            assert_eq!(repo.worktrees().wait().unwrap().len(), 2);
            // The main worktree and the one open here are refused.
            assert!(repo.remove_refusal(&dir).wait().unwrap().is_some());
            assert!(repo.remove_worktree(&dir, true).wait().is_err());
            let other = user_repo(&wt);
            assert!(other.remove_refusal(&wt).wait().unwrap().is_some());
            assert!(other.remove_worktree(&wt, true).wait().is_err());
            assert!(wt.exists());

            assert!(repo.remove_refusal(&wt).wait().unwrap().is_none());
            repo.remove_worktree(&wt, false).wait().unwrap();
            assert!(!wt.exists(), "{which:?}: the folder is gone");
            let list = repo.worktrees().wait().unwrap();
            assert_eq!(list.len(), 1, "{which:?}: git worktree list drops it");
            assert!(
                !git(&dir, &["worktree", "list", "--porcelain"]).contains("wt-feat"),
                "{which:?}"
            );

            let plan = repo.delete_plan("feat", None).wait().unwrap();
            assert!(plan.local && plan.remote.is_some() && !plan.checked_out);
            repo.delete_branch_in(&plan, which, true, &Progress::default())
                .wait()
                .unwrap();
            let local = git(&dir, &["branch", "--list", "feat"]);
            let on_remote = git(&remote, &["branch", "--list", "feat"]);
            assert_eq!(local.trim().is_empty(), which.local(), "{which:?} local");
            assert_eq!(
                on_remote.trim().is_empty(),
                which.remote(),
                "{which:?} remote"
            );
        }
    }

    /// Publish with an address: a repo with no remote gets `origin`, and the first push sets
    /// the upstream by itself.
    #[test]
    fn add_remote_then_push_sets_the_upstream() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("work");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        git(
            tmp.path(),
            &["init", "-q", "--bare", "-b", "main", "remote.git"],
        );
        commit(&dir, "f", "one");
        let repo = user_repo(&dir);
        let err = repo
            .push_branch(false, false, &Progress::default())
            .unwrap_err();
        assert_eq!(
            crate::git::problem::classify(&err.to_string()),
            Some(crate::git::problem::Problem::NoRemote)
        );
        let url = tmp.path().join("remote.git");
        repo.add_remote("origin", url.to_str().unwrap())
            .wait()
            .unwrap();
        assert_eq!(repo.remotes().wait().unwrap(), vec!["origin".to_string()]);
        repo.push_branch(false, false, &Progress::default())
            .unwrap();
        let up = git(&dir, &["rev-parse", "--abbrev-ref", "main@{upstream}"]);
        assert_eq!(up.trim(), "origin/main");
        let again = repo
            .add_remote("origin", url.to_str().unwrap())
            .wait()
            .unwrap_err();
        assert_eq!(
            crate::git::problem::classify(&again.to_string()),
            Some(crate::git::problem::Problem::RemoteExists)
        );
    }

    #[test]
    fn integration_switches_the_named_branch_and_preserves_dirty_work() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        commit(tmp.path(), "base", "base");
        let repo = user_repo(tmp.path());
        repo.create_branch("a", "HEAD", true).wait().unwrap();
        commit(tmp.path(), "a", "a");
        repo.create_branch("b", "main", false).wait().unwrap();
        repo.checkout_branch("main").wait().unwrap();
        let before = git(tmp.path(), &["rev-parse", "main"]);
        let preview = repo
            .preview(&crate::git::preview::Risky::MergeInto {
                branch: "b".into(),
                from: "a".into(),
            })
            .wait()
            .unwrap();
        assert_eq!(preview.moved.len(), 1);
        assert_eq!(
            repo.status().wait().unwrap().branch.head.as_deref(),
            Some("main")
        );
        std::fs::write(tmp.path().join("untracked"), "keep me").unwrap();
        assert!(repo.checkout_and_merge("b", "a").wait().is_err());
        assert_eq!(
            repo.status().wait().unwrap().branch.head.as_deref(),
            Some("main")
        );
        // Adopt the untracked file as user work before retrying.
        git(tmp.path(), &["add", "untracked"]);
        git(tmp.path(), &["commit", "-qm", "keep work"]);
        repo.checkout_and_merge("b", "a").wait().unwrap();
        assert_eq!(
            repo.status().wait().unwrap().branch.head.as_deref(),
            Some("b")
        );
        assert_eq!(
            git(tmp.path(), &["rev-parse", "b"]),
            git(tmp.path(), &["rev-parse", "a"])
        );
        assert_ne!(git(tmp.path(), &["rev-parse", "main"]), before);
        let main = git(tmp.path(), &["rev-parse", "main"]);
        repo.checkout_and_rebase("a", "main").wait().unwrap();
        assert_eq!(
            repo.status().wait().unwrap().branch.head.as_deref(),
            Some("a")
        );
        assert_eq!(git(tmp.path(), &["rev-parse", "main"]), main);
        assert!(repo.checkout_and_merge("missing", "a").wait().is_err());
    }

    #[test]
    fn pure_helpers() {
        assert_eq!(PullMode::default(), PullMode::FfIfPossible);
        assert_eq!(
            toml::to_string(&crate::app::settings::Settings {
                pull_mode: PullMode::FfOnly,
                ..Default::default()
            })
            .unwrap()
            .lines()
            .find(|l| l.starts_with("pull_mode")),
            Some("pull_mode = \"ff-only\"")
        );
        assert_eq!(
            clone_folder_name("https://github.com/a/b.git").as_deref(),
            Some("b")
        );
        assert_eq!(clone_folder_name("git@host:a/c").as_deref(), Some("c"));
        assert_eq!(clone_folder_name("C:\\src\\d\\").as_deref(), Some("d"));
        assert_eq!(clone_folder_name(""), None);
        assert_eq!(
            parse_remote_urls(
                b"remote.origin.url\nhttps://github.com/a/b.git\0remote.my.fork.url\ngit@x:y\0"
            ),
            vec![
                (
                    "origin".to_string(),
                    "https://github.com/a/b.git".to_string()
                ),
                ("my.fork".to_string(), "git@x:y".to_string())
            ]
        );
        let remotes = vec!["origin".to_string()];
        assert_eq!(
            local_name_for("origin/feat/x", &remotes).as_deref(),
            Some("feat/x")
        );
    }

    #[test]
    fn creates_renames_checks_out_and_deletes_branches() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("work");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        commit(&dir, "f", "one");
        let repo = user_repo(&dir);
        assert!(repo.create_branch("-x", "HEAD", false).wait().is_err());
        assert!(
            repo.create_branch("bad..name", "HEAD", false)
                .wait()
                .is_err()
        );
        repo.create_branch("feat", "HEAD", false).wait().unwrap();
        repo.rename_branch("feat", "feature").wait().unwrap();
        repo.checkout_branch("feature").wait().unwrap();
        assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "feature");
        commit(&dir, "g", "two");
        repo.checkout_branch("main").wait().unwrap();

        // Unmerged: refused without force, with an error the UI recognises.
        let err = repo.delete_branch("feature", false).wait().unwrap_err();
        assert!(is_unmerged_error(&err), "{err}");
        repo.delete_branch("feature", true).wait().unwrap();
        assert!(!repo.branch_exists("feature").wait());

        // Create-and-switch at a commit, then a detached checkout.
        let first = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        repo.create_branch("here", &first, true).wait().unwrap();
        assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "here");
        repo.checkout_detached(&first).wait().unwrap();
        assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "");
        // A merged branch deletes without force.
        repo.delete_branch("here", false).wait().unwrap();
    }

    #[test]
    fn parses_lost_commits_and_offers_the_places_that_exist() {
        let out = b"abc1234\x1ffeat: one\x1e\ndef5678\x1ffix: two words\x1e\n";
        assert_eq!(
            parse_lost(out),
            vec![
                LostCommit {
                    id: "abc1234".into(),
                    summary: "feat: one".into()
                },
                LostCommit {
                    id: "def5678".into(),
                    summary: "fix: two words".into()
                },
            ]
        );
        assert!(parse_lost(b"").is_empty());
        assert_eq!(
            DeleteWhere::default_for(true, true),
            Some(DeleteWhere::Local)
        );
        assert_eq!(
            DeleteWhere::default_for(false, true),
            Some(DeleteWhere::Remote)
        );
        assert_eq!(DeleteWhere::default_for(false, false), None);
        assert_eq!(DeleteWhere::choices(true, true).len(), 3);
        assert_eq!(DeleteWhere::choices(false, true), vec![DeleteWhere::Remote]);
        let plan = DeletePlan {
            name: "x".into(),
            local: true,
            checked_out: false,
            remote: Some(("origin".into(), "x".into())),
        };
        let a = lost_args(&plan, DeleteWhere::Both).unwrap();
        assert!(a.contains(&"refs/heads/x".to_string()));
        assert!(a.contains(&"--exclude=refs/remotes/origin/x".to_string()));
        assert_eq!(a.last().map(String::as_str), Some("--"));
        let local_only = DeletePlan {
            remote: None,
            ..plan
        };
        assert!(lost_args(&local_only, DeleteWhere::Remote).is_none());
    }

    /// Delete a branch here, on the remote, or both, against a bare remote.
    #[test]
    fn deletes_a_branch_locally_remotely_or_both() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, remote, repo) = with_remote(tmp.path());
        let p = Progress::default();
        let on_remote = |b: &str| !git(&remote, &["branch", "--list", b]).trim().is_empty();

        // The checked-out branch is refused, in plain words, and left alone.
        let plan = repo.delete_plan("main", None).wait().unwrap();
        assert!(plan.checked_out);
        assert_eq!(plan.remote, Some(("origin".into(), "main".into())));
        let err = repo
            .delete_branch_in(&plan, DeleteWhere::Local, true, &p)
            .wait()
            .unwrap_err();
        assert!(err.to_string().contains("checked out"), "{err}");

        // A pushed branch with one commit only on it.
        git(&dir, &["checkout", "-q", "-b", "feat"]);
        commit(&dir, "g", "only on feat");
        git(&dir, &["push", "-q", "-u", "origin", "feat"]);
        git(&dir, &["checkout", "-q", "main"]);
        let plan = repo.delete_plan("feat", None).wait().unwrap();
        assert!(plan.local && !plan.checked_out);
        assert_eq!(plan.remote, Some(("origin".into(), "feat".into())));
        // Deleting one copy loses nothing (the other holds it); both loses the commit.
        assert!(
            repo.lost_commits(&plan, DeleteWhere::Local)
                .wait()
                .unwrap()
                .is_empty()
        );
        assert!(
            repo.lost_commits(&plan, DeleteWhere::Remote)
                .wait()
                .unwrap()
                .is_empty()
        );
        let lost = repo.lost_commits(&plan, DeleteWhere::Both).wait().unwrap();
        assert_eq!(lost.len(), 1);
        assert_eq!(lost[0].summary, "only on feat");

        // Remote only: the local branch stays, a backup ref is written.
        repo.delete_branch_in(&plan, DeleteWhere::Remote, false, &p)
            .wait()
            .unwrap();
        assert!(!on_remote("feat"));
        assert!(repo.branch_exists("feat").wait());
        assert!(
            repo.backups()
                .wait()
                .unwrap()
                .iter()
                .any(|b| b.action == "delete-remote-branch")
        );
        // Now the local copy is the last: it would lose the commit, so -d refuses.
        git(&dir, &["fetch", "-q", "--prune"]);
        let plan = repo.delete_plan("feat", None).wait().unwrap();
        assert_eq!(plan.remote, None);
        assert_eq!(
            repo.lost_commits(&plan, DeleteWhere::Local)
                .wait()
                .unwrap()
                .len(),
            1
        );
        assert!(
            repo.delete_branch_in(&plan, DeleteWhere::Remote, false, &p)
                .wait()
                .is_err()
        );
        let err = repo
            .delete_branch_in(&plan, DeleteWhere::Local, false, &p)
            .wait()
            .unwrap_err();
        assert!(is_unmerged_error(&err), "{err}");
        repo.delete_branch_in(&plan, DeleteWhere::Local, true, &p)
            .wait()
            .unwrap();
        assert!(!repo.branch_exists("feat").wait());

        // Both at once, and a remote row naming its copy.
        git(&dir, &["checkout", "-q", "-b", "both"]);
        git(&dir, &["push", "-q", "-u", "origin", "both"]);
        git(&dir, &["checkout", "-q", "main"]);
        let plan = repo
            .delete_plan("both", Some(("origin", "both")))
            .wait()
            .unwrap();
        repo.delete_branch_in(&plan, DeleteWhere::Both, false, &p)
            .wait()
            .unwrap();
        assert!(!on_remote("both"));
        assert!(!repo.branch_exists("both").wait());
    }

    #[test]
    fn tags_lightweight_annotated_pushed_and_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, remote, repo) = with_remote(tmp.path());
        assert!(repo.create_tag("bad tag", "HEAD", None).wait().is_err());
        repo.create_tag("v1", "HEAD", None).wait().unwrap();
        repo.create_tag("v2", "HEAD", Some("Release \"two\"\n\n-- notes"))
            .wait()
            .unwrap();
        assert_eq!(git(&dir, &["cat-file", "-t", "v1"]).trim(), "commit");
        assert_eq!(git(&dir, &["cat-file", "-t", "v2"]).trim(), "tag");
        assert!(git(&dir, &["tag", "-l", "-n9", "v2"]).contains("Release \"two\""));
        repo.push_tag("origin", "v2", &Progress::default())
            .wait()
            .unwrap();
        assert_eq!(git(&remote, &["tag", "-l"]).trim(), "v2");
        let on_remote = repo.remote_tags("origin").wait().unwrap();
        assert!(on_remote.contains("v2") && !on_remote.contains("v1"));
        repo.delete_tag("v1").wait().unwrap();
        assert_eq!(git(&dir, &["tag", "-l"]).trim(), "v2");
    }

    #[test]
    fn upstream_ahead_behind_fetch_prune_and_remote_checkout() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, remote, repo) = with_remote(tmp.path());
        // A second clone moves the remote on and adds a branch.
        let other = tmp.path().join("other");
        git(
            tmp.path(),
            &["clone", "-q", remote.to_str().unwrap(), "other"],
        );
        commit(&other, "o", "remote work");
        git(
            &other,
            &["push", "-q", "origin", "main", "HEAD:refs/heads/topic"],
        );
        commit(&dir, "l", "local work");

        repo.fetch_all(Mode::Background, &Progress::default())
            .wait()
            .unwrap();
        let refs = repo.refs().wait().unwrap();
        let main = refs
            .iter()
            .find(|r| r.kind == RefKind::Branch && r.name == "main")
            .unwrap();
        assert_eq!(main.upstream.as_deref(), Some("origin/main"));
        assert_eq!((main.ahead, main.behind), (1, 1));
        assert!(refs.iter().any(|r| r.name == "origin/topic"));
        assert_eq!(repo.remotes().wait().unwrap(), vec!["origin".to_string()]);
        assert_eq!(repo.remote_urls().wait().unwrap()[0].0, "origin");

        // Diverged: a fast-forward-only pull fails with a recognisable error.
        let err = repo
            .pull(PullMode::FfOnly, &Progress::default())
            .wait()
            .unwrap_err();
        assert!(is_diverged_error(&err), "{err}");
        repo.pull(PullMode::Rebase, &Progress::default())
            .wait()
            .unwrap();
        assert_eq!(git(&dir, &["rev-list", "--count", "HEAD"]).trim(), "3");

        // Remote branch -> tracking branch, then upstream set by hand.
        repo.checkout_remote("origin/topic", "topic")
            .wait()
            .unwrap();
        assert_eq!(
            git(&dir, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]).trim(),
            "origin/topic"
        );
        repo.create_branch("side", "HEAD", false).wait().unwrap();
        repo.set_upstream("side", "origin/main").wait().unwrap();
        assert_eq!(
            git(&dir, &["rev-parse", "--abbrev-ref", "side@{upstream}"]).trim(),
            "origin/main"
        );

        // Deleting the remote branch from elsewhere, then fetch --prune drops it here.
        git(&other, &["push", "-q", "origin", "--delete", "topic"]);
        repo.fetch_all(Mode::User, &Progress::default())
            .wait()
            .unwrap();
        let refs = repo.refs().wait().unwrap();
        assert!(!refs.iter().any(|r| r.name == "origin/topic"));
        assert!(refs.iter().find(|r| r.name == "topic").unwrap().gone);

        // Delete a remote branch from the app.
        git(&dir, &["push", "-q", "origin", "side"]);
        repo.delete_remote_branch("origin", "side", &Progress::default())
            .wait()
            .unwrap();
        assert!(
            git(&remote, &["branch", "--list", "side"])
                .trim()
                .is_empty()
        );
    }

    #[test]
    fn force_with_lease_is_refused_when_the_remote_moved() {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, remote, repo) = with_remote(tmp.path());
        let other = tmp.path().join("other");
        git(
            tmp.path(),
            &["clone", "-q", remote.to_str().unwrap(), "other"],
        );
        // Someone else pushes; we rewrite our commit without fetching.
        commit(&other, "o", "theirs");
        git(&other, &["push", "-q"]);
        git(&dir, &["commit", "-q", "--amend", "-m", "rewritten"]);
        assert!(repo.push_branch(true, false, &Progress::default()).is_err());
        assert!(
            repo.push_branch(true, true, &Progress::default()).is_err(),
            "the lease protects their commit"
        );
        assert_eq!(git(&remote, &["log", "-1", "--format=%s"]).trim(), "theirs");
        // A fetch alone is not enough: the branch never included their commit
        // (`--force-if-includes`), so it is still refused.
        repo.fetch_all(Mode::User, &Progress::default())
            .wait()
            .unwrap();
        assert!(
            repo.push_branch(true, true, &Progress::default()).is_err(),
            "fetched but not looked at"
        );
        assert_eq!(git(&remote, &["log", "-1", "--format=%s"]).trim(), "theirs");
        // Once the branch has taken in what was fetched (here: moved onto it, then rewritten),
        // the force push goes through.
        git(&dir, &["reset", "-q", "--keep", "origin/main"]);
        git(&dir, &["commit", "-q", "--amend", "-m", "rewritten"]);
        repo.push_branch(true, true, &Progress::default()).unwrap();
        assert_eq!(
            git(&remote, &["log", "-1", "--format=%s"]).trim(),
            "rewritten"
        );
    }

    #[test]
    fn clones_with_progress_and_cancels() {
        let tmp = tempfile::tempdir().unwrap();
        let (_dir, remote, _repo) = with_remote(tmp.path());
        let dest = tmp.path().join("cloned");
        let log = CommandLog::default();
        clone(
            Path::new("git"),
            remote.to_str().unwrap(),
            &dest,
            &log,
            &Progress::default(),
        )
        .wait()
        .unwrap();
        assert!(dest.join("f").exists());
        assert!(
            log.snapshot()[0]
                .display
                .starts_with("git clone --progress --")
        );
        let p = Progress::default();
        p.cancel();
        let res = clone(
            Path::new("git"),
            remote.to_str().unwrap(),
            &tmp.path().join("c2"),
            &log,
            &p,
        )
        .wait();
        assert!(res.is_ok() || matches!(res, Err(GitError::Cancelled)));
    }
}
