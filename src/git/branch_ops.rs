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
    /// Rebase local commits onto the upstream, keeping merges made here (`git pull
    /// --rebase=merges`; plain `--rebase` would flatten them).
    Rebase,
}

impl PullMode {
    pub fn args(self) -> &'static [&'static str] {
        match self {
            PullMode::FfIfPossible => &["pull", "--progress", "--no-rebase", "--ff"],
            PullMode::FfOnly => &["pull", "--progress", "--ff-only"],
            PullMode::Rebase => &["pull", "--progress", "--rebase=merges"],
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

    /// The local branch to use for `remote_branch` (`upstream/main`): its own name, unless a
    /// branch of that name follows another remote branch. That one is somebody else's `main`,
    /// so this gets a name of its own (`upstream-main`). `None` when no remote has it.
    pub async fn local_branch_for(
        &self,
        remote_branch: &str,
        remotes: &[String],
    ) -> Result<Option<String>, GitError> {
        let Some((remote, name)) = super::refs::split_remote(remote_branch, remotes) else {
            return Ok(None);
        };
        let ours = format!("refs/remotes/{remote_branch}");
        let mut local = name.to_string();
        for n in 1.. {
            let out = self
                .git
                .run_async(
                    [
                        "for-each-ref",
                        "--format=%(refname)%00%(upstream)",
                        &format!("refs/heads/{local}"),
                    ],
                    Mode::Background,
                )
                .await?;
            // The pattern also matches branches under `<local>/`.
            let out = String::from_utf8_lossy(&out);
            let own = format!("refs/heads/{local}");
            let follows = out
                .lines()
                .filter_map(|l| l.split_once('\0'))
                .find(|(name, _)| *name == own)
                .map(|(_, upstream)| upstream);
            if follows.is_none_or(|up| up.is_empty() || up == ours) {
                break;
            }
            local = match n {
                1 => format!("{remote}-{name}"),
                _ => format!("{remote}-{name}-{n}"),
            };
        }
        Ok(Some(local))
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

    /// Fast-forwards the checked-out branch to `remote_branch` (it is only behind).
    pub(super) async fn fast_forward_to(&self, remote_branch: &str) -> Result<(), GitError> {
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

    /// Fetches what the current branch syncs with, and nothing else.
    pub async fn fetch_upstream(&self, progress: &Progress) -> Result<(), GitError> {
        self.git
            .run_streaming_async(["fetch", "--progress"], Mode::User, progress)
            .await
            .map(|_| ())
    }

    /// Whether the branch the current one syncs with still exists here.
    pub async fn has_upstream_commit(&self) -> bool {
        let args = ["rev-parse", "--verify", "--quiet", "@{upstream}^{commit}"];
        self.git.run_async(args, Mode::Background).await.is_ok()
    }

    /// Moves the current branch straight ahead to the one it syncs with, or refuses: never a
    /// merge commit, a rebase or a stash, whatever the user's settings say.
    pub async fn catch_up(&self) -> Result<(), GitError> {
        let args = ["merge", "--ff-only", "--no-autostash", "@{upstream}"];
        self.git.run_async(args, Mode::User).await.map(|_| ())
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
mod tests;
