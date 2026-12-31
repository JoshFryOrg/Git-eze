//! Providers ("forges"): GitHub today, others to come. Views, the command line and AI features
//! talk only to the [`Forge`] trait and its neutral [`types`]; each backend runs its provider's
//! own CLI through [`Runner`](crate::git::Runner) (logged, argument vectors, machine output read
//! by pure parsers) and declares its [`Capabilities`]. Full rules: `rulebook/forges.md`.

pub mod accounts;
pub mod azure;
pub mod bitbucket;
pub mod capabilities;
pub mod dispatch;
#[cfg(test)]
pub mod fake;
pub mod gitea;
pub mod github;
pub mod gitlab;
pub mod none;
pub mod pictures;
pub mod remote;
pub mod signin;
pub mod types;

use std::path::PathBuf;
use std::sync::Arc;

use crate::git::{CommandLog, GitError};

pub use capabilities::Capabilities;
pub use dispatch::{NewRun, StartedRun, Workflow};
pub use github::{Availability, Problem};
pub use none::NoForge;
pub use remote::{RemoteForge, detect, format_host_overrides, parse_host_overrides};
pub use types::*;

/// Which backend a remote uses.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum ForgeKind {
    #[default]
    #[serde(rename = "github")]
    GitHub,
    /// GitLab (gitlab.com or a self-hosted server), through `glab`.
    #[serde(rename = "gitlab")]
    GitLab,
    /// Azure DevOps (the service or a self-hosted server), through `az` and its `azure-devops`
    /// extension.
    #[serde(rename = "azure-devops")]
    AzureDevOps,
    /// Gitea or Forgejo (gitea.com, codeberg.org or a self-hosted server), through `tea`.
    #[serde(rename = "gitea")]
    Gitea,
    /// Bitbucket Cloud, using the repository's saved git credential.
    #[serde(rename = "bitbucket")]
    Bitbucket,
    /// No provider: plain git over SSH or HTTPS, a local remote, or no remote ([`NoForge`]).
    Plain,
}

impl ForgeKind {
    pub fn capabilities(self) -> Capabilities {
        match self {
            ForgeKind::GitHub => Capabilities::ALL,
            // No browser sign-in: glab's web flow needs its own terminal prompts.
            // One account per host: glab's keyring token is per host (plan D5, B).
            // Line comments and replies through `glab api` discussions (N3a).
            // A pipeline's retry runs its failed and stopped jobs only, so no "run all again".
            ForgeKind::GitLab => Capabilities {
                fork: false,
                rerun_all: false,
                request_changes: false,
                browser_signin: false,
                many_accounts_per_host: false,
                ..Capabilities::ALL
            },
            // No releases or re-runs (no `az` command with machine output for them); sign-in by
            // a pasted personal access token only.
            // Line comments and replies are threads through `az devops invoke` (N3a).
            // Azure DevOps threads have no pending state: each comment is sent at once (D4).
            // Labels, assignees, reviewers, closing and comment edits are built for GitHub and
            // GitLab first (plan phase 5); the other providers keep them off until theirs are.
            // A new pull request takes labels in its JSON body and reviewers by `az repos pr
            // reviewer add` after; Azure DevOps pull requests have no assignees.
            ForgeKind::AzureDevOps => Capabilities {
                fork: false,
                start_runs: false,
                new_assignees: false,
                run_logs: false,
                cancel_runs: false,
                rerun_all: false,
                pending_review: false,
                labels: false,
                assignees: false,
                reviewer_requests: false,
                close_reopen: false,
                edit_comments: false,
                releases: false,
                timeline: false,
                issue_view: false,
                check_reruns: false,
                browser_signin: false,
                ..Capabilities::ALL
            },
            // tea has no machine output for checks or runs, no drafts, and takes a token or any
            // typed text only as an argument (`forge::gitea`). Line comments go through
            // `tea api` as a review; Gitea's API has no way to answer one comment (N3a).
            // Drafts are Gitea's own `WIP:` title prefix (D3, C). The conversation and the issue
            // view read and write through `tea api`, typed text in a JSON file.
            // `tea pulls create` takes `--labels` and `--assignees` but has no reviewers flag.
            ForgeKind::Gitea => Capabilities {
                fork: false,
                start_runs: false,
                new_reviewers: false,
                run_logs: false,
                cancel_runs: false,
                rerun_all: false,
                labels: false,
                assignees: false,
                reviewer_requests: false,
                close_reopen: false,
                edit_comments: false,
                review_replies: false,
                checks: false,
                check_reruns: false,
                token_signin: false,
                browser_signin: false,
                ..Capabilities::ALL
            },
            ForgeKind::Bitbucket => Capabilities {
                change_requests: true,
                drafts: true,
                reviews: true,
                request_changes: true,
                git_credentials: true,
                merge: true,
                checks: true,
                many_accounts_per_host: true,
                // Reviewers go in the new pull request's body; Bitbucket has no labels or
                // assignees on pull requests.
                new_reviewers: true,
                ..Capabilities::NONE
            },
            ForgeKind::Plain => Capabilities::NONE,
        }
    }

    /// The name used in settings (`github`, `plain`).
    pub fn key(self) -> &'static str {
        match self {
            ForgeKind::GitHub => "github",
            ForgeKind::GitLab => "gitlab",
            ForgeKind::AzureDevOps => "azure-devops",
            ForgeKind::Gitea => "gitea",
            ForgeKind::Bitbucket => "bitbucket",
            ForgeKind::Plain => "plain",
        }
    }

    pub fn from_key(k: &str) -> Option<ForgeKind> {
        Self::ALL.into_iter().find(|f| f.key() == k)
    }

    /// Every backend, for settings lists and contract tests.
    pub const ALL: [ForgeKind; 6] = [
        ForgeKind::GitHub,
        ForgeKind::GitLab,
        ForgeKind::AzureDevOps,
        ForgeKind::Gitea,
        ForgeKind::Bitbucket,
        ForgeKind::Plain,
    ];
}

/// A provider call in flight: the boxed future every [`Forge`] method returns, so the trait can
/// stay a `dyn Forge` (an `async fn` in a trait cannot). Awaiting it holds no thread while the
/// provider's CLI runs.
pub type ForgeFuture<'a, T> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, GitError>> + Send + 'a>>;

/// One provider repository, as every view sees it. Reads run in `Mode::Background`, actions in
/// `Mode::User`; text a user typed reaches the CLI as a file, never as an argument. Every call is
/// async ([`ForgeFuture`]): a provider that is slow or offline never holds up git.
pub trait Forge: Send + Sync {
    fn kind(&self) -> ForgeKind;
    fn capabilities(&self) -> Capabilities {
        self.kind().capabilities()
    }
    /// The open change requests.
    fn change_requests(&self) -> ForgeFuture<'_, Vec<ChangeRequest>>;
    fn change_request(&self, number: u64) -> ForgeFuture<'_, ChangeRequestDetail>;
    /// The newest merged change request from `branch` of this repository (not a fork's); `None`
    /// where the provider's backend does not look.
    fn merged_from<'a>(&'a self, _branch: &'a str) -> ForgeFuture<'a, Option<ChangeRequest>> {
        Box::pin(async { Ok(None) })
    }
    /// A change request's checks; none is an empty list, not an error.
    fn checks(&self, number: u64) -> ForgeFuture<'_, Vec<Check>>;
    /// The newest CI run of each pipeline for commit `head` on `branch`.
    fn runs<'a>(&'a self, branch: &'a str, head: &'a str) -> ForgeFuture<'a, Vec<CheckRun>>;
    fn issues(&self) -> ForgeFuture<'_, Vec<Issue>>;
    /// The most recently closed issues, read only when asked for (the Closed filter). Empty
    /// without `issue_view`.
    fn closed_issues(&self) -> ForgeFuture<'_, Vec<Issue>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// The newest releases; none (or no capability) is an empty list.
    fn releases(&self) -> ForgeFuture<'_, Vec<Release>>;
    /// Sorts one of this backend's failed commands into what the UI acts on, by its CLI's own
    /// phrases.
    fn problem(&self, e: &GitError) -> Problem {
        generic_problem(e)
    }
    fn default_branch(&self) -> ForgeFuture<'_, String>;
    /// Opens a change request; returns its URL.
    fn create_change_request<'a>(&'a self, new: &'a NewChangeRequest) -> ForgeFuture<'a, String>;
    fn checkout(&self, number: u64) -> ForgeFuture<'_, ()>;
    fn merge(&self, number: u64, method: MergeMethod, delete: bool) -> ForgeFuture<'_, ()>;
    /// The ways this repository allows merging; all three where the provider does not say.
    fn merge_methods(&self) -> ForgeFuture<'_, Vec<MergeMethod>> {
        Box::pin(async { Ok(MergeMethod::ALL.to_vec()) })
    }
    fn set_draft(&self, number: u64, draft: bool) -> ForgeFuture<'_, ()>;
    /// How many commits of the base an open change request's branch does not have; `None` where
    /// the provider's backend cannot bring it up to date ([`Forge::update_branch`]).
    fn behind<'a>(&'a self, _cr: &'a ChangeRequestDetail) -> ForgeFuture<'a, Option<u64>> {
        Box::pin(async { Ok(None) })
    }
    /// Merges the base into the change request's branch, on the server.
    fn update_branch(&self, _number: u64) -> ForgeFuture<'_, ()> {
        Box::pin(async { Err(GitError::Other("not offered by this provider".into())) })
    }
    fn comment<'a>(&'a self, number: u64, body: &'a str) -> ForgeFuture<'a, ()>;
    fn review<'a>(&'a self, number: u64, kind: ReviewKind, body: &'a str) -> ForgeFuture<'a, ()>;
    fn rerun_failed(&self, run_id: u64) -> ForgeFuture<'_, ()>;
    /// A change request's conversation (comments and reviews), oldest first. Empty without
    /// `timeline`.
    fn timeline(&self, _number: u64) -> ForgeFuture<'_, Vec<TimelineItem>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// One issue with its comments. Refused without `issue_view`.
    fn issue(&self, _number: u64) -> ForgeFuture<'_, IssueDetail> {
        Box::pin(async { Err(unsupported("issues")) })
    }
    /// Comments on an issue. Refused without `issue_view`.
    fn issue_comment<'a>(&'a self, _number: u64, _body: &'a str) -> ForgeFuture<'a, ()> {
        Box::pin(async { Err(unsupported("issues")) })
    }
    /// Closes (`open` false) or reopens an issue. Refused without `issue_view`.
    fn set_issue_state(&self, _number: u64, _open: bool) -> ForgeFuture<'_, ()> {
        Box::pin(async { Err(unsupported("issues")) })
    }
    /// Opens an issue; returns its address. Refused without `issue_view`.
    fn create_issue<'a>(&'a self, _new: &'a NewIssue) -> ForgeFuture<'a, String> {
        Box::pin(async { Err(unsupported("issues")) })
    }
    /// The comments on lines of a change request's diff (N3a); none, or no capability, is an
    /// empty list.
    fn review_comments(&self, _number: u64) -> ForgeFuture<'_, Vec<ReviewComment>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// Comments on a line (or a range of lines) of the diff; a suggested change is a comment
    /// whose body holds a `suggestion` block ([`suggestion_body`]). Refused without
    /// `inline_comments`.
    fn add_review_comment<'a>(
        &'a self,
        _number: u64,
        _c: &'a NewReviewComment,
    ) -> ForgeFuture<'a, ()> {
        Box::pin(async {
            Err(GitError::Other(
                "this provider does not take comments on lines from the app".into(),
            ))
        })
    }
    /// A CI run's jobs. Empty without `run_logs`.
    fn run_jobs(&self, _run_id: u64) -> ForgeFuture<'_, Vec<RunJob>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// One job's whole log as the provider gives it; [`job_log_lines`] makes it what the app
    /// shows (CPU work, so the caller runs it off the UI thread). Refused without `run_logs`.
    fn job_log(&self, _run_id: u64, _job_id: u64) -> ForgeFuture<'_, Vec<u8>> {
        Box::pin(async { Err(unsupported("CI logs")) })
    }
    /// Whether this provider's program can fetch the picture at `url` from a body or comment
    /// (D1: its own attachment hosts only). Any other picture stays a link.
    fn owns_picture(&self, _url: &str) -> bool {
        false
    }
    /// The bytes of a picture [`Forge::owns_picture`] said yes to, through the provider's
    /// program in the background (never the app's own network). Check them with
    /// [`pictures::accept`] before use.
    fn picture<'a>(&'a self, _url: &'a str) -> ForgeFuture<'a, Vec<u8>> {
        Box::pin(async { Err(unsupported("pictures")) })
    }
    /// Copies the repository to the signed-in account, or finds the copy already there. Refused
    /// without `fork`.
    fn fork(&self) -> ForgeFuture<'_, types::Fork> {
        Box::pin(async { Err(unsupported("forks")) })
    }
    /// Stops a run still going. Refused without `cancel_runs`.
    fn cancel_run(&self, _run_id: u64) -> ForgeFuture<'_, ()> {
        Box::pin(async { Err(unsupported("stopping CI runs")) })
    }
    /// Starts every job of a run again. Refused without `rerun_all`.
    fn rerun_all(&self, _run_id: u64) -> ForgeFuture<'_, ()> {
        Box::pin(async { Err(unsupported("running CI again")) })
    }
    /// What can be started by hand on the branch or tag `on`, with the values each asks for.
    /// Empty without `start_runs`.
    fn workflows<'a>(&'a self, _on: &'a str) -> ForgeFuture<'a, Vec<Workflow>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// Starts a run by hand, its values checked by [`dispatch::fill`]. Refused without
    /// `start_runs`.
    fn start_run<'a>(&'a self, _new: &'a NewRun) -> ForgeFuture<'a, StartedRun> {
        Box::pin(async { Err(unsupported("starting CI runs")) })
    }
    /// The repository's labels with their colours; none, or no capability, is an empty list.
    fn labels(&self) -> ForgeFuture<'_, Vec<LabelInfo>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// Who can be assigned or asked to review. Empty without `assignees`.
    fn assignable_users(&self) -> ForgeFuture<'_, Vec<ForgeUser>> {
        Box::pin(async { Ok(Vec::new()) })
    }
    /// Adds and takes away labels. Refused without `labels`.
    fn set_labels<'a>(&'a self, _on: Item, _c: &'a Change) -> ForgeFuture<'a, ()> {
        Box::pin(async { Err(unsupported("labels")) })
    }
    /// Assigns and unassigns people. Refused without `assignees`.
    fn set_assignees<'a>(&'a self, _on: Item, _c: &'a Change) -> ForgeFuture<'a, ()> {
        Box::pin(async { Err(unsupported("assignees")) })
    }
    /// Asks people to review, or takes the request back. Refused without `reviewer_requests`.
    fn request_reviewers<'a>(&'a self, _number: u64, _c: &'a Change) -> ForgeFuture<'a, ()> {
        Box::pin(async { Err(unsupported("review requests")) })
    }
    /// Closes a change request without merging (`open` false), or reopens it. Refused without
    /// `close_reopen`.
    fn set_change_request_open(&self, _number: u64, _open: bool) -> ForgeFuture<'_, ()> {
        Box::pin(async { Err(unsupported("closing pull requests")) })
    }
    /// Replaces the text of comment `id` (a [`TimelineItem::id`]). Refused without
    /// `edit_comments`.
    fn edit_comment<'a>(&'a self, _on: Item, _id: &'a str, _body: &'a str) -> ForgeFuture<'a, ()> {
        Box::pin(async { Err(unsupported("editing comments")) })
    }
    /// Sends comments on lines and a verdict as one review (D4). Without `pending_review` each
    /// comment is sent on its own, then the verdict (or the summary as a comment).
    fn submit_review<'a>(&'a self, number: u64, r: &'a NewReview) -> ForgeFuture<'a, ()> {
        Box::pin(async move {
            for c in &r.comments {
                self.add_review_comment(number, c).await?;
            }
            match r.verdict {
                Some(kind) => self.review(number, kind, &r.body).await,
                None if !r.body.trim().is_empty() => self.comment(number, &r.body).await,
                None => Ok(()),
            }
        })
    }
    /// Answers the thread `to` is in (`to` is any comment of it, as read by
    /// [`Forge::review_comments`]). Refused without `review_replies`.
    fn reply_review_comment<'a>(
        &'a self,
        _number: u64,
        _to: &'a ReviewComment,
        _body: &'a str,
    ) -> ForgeFuture<'a, ()> {
        Box::pin(async {
            Err(GitError::Other(
                "this provider cannot answer a comment from the app".into(),
            ))
        })
    }
}

/// A job's log as the app shows it (D8): the provider's own line format read, colour codes
/// taken out, every line kept. Pure.
pub fn job_log_lines(kind: ForgeKind, raw: &[u8]) -> JobLog {
    let text = match kind {
        ForgeKind::GitHub => github::model::job_log_text(raw),
        _ => String::from_utf8_lossy(raw).into_owned(),
    };
    JobLog::from_text(&text)
}

/// The error a backend gives for a call its provider cannot make from the app.
pub fn unsupported(what: &str) -> GitError {
    GitError::Other(format!("this provider does not offer {what} in the app"))
}

/// Everything needed to reach one provider repository from one local repo folder.
#[derive(Clone)]
pub struct Target {
    pub kind: ForgeKind,
    /// The provider's CLI (`gh`, ...), from settings.
    pub program: PathBuf,
    pub dir: PathBuf,
    pub log: CommandLog,
    /// The repository on the provider (`owner/name`, or a GitLab group path); empty for plain git.
    pub repo: String,
    /// The provider's host (a self-hosted server's); `None` is the provider's public host.
    pub host: Option<String>,
    /// The app-managed account folder (D15); `None` is the CLI's own config.
    pub config_dir: Option<PathBuf>,
}

impl Target {
    /// The backend for this target.
    pub fn open(&self) -> Arc<dyn Forge> {
        self.open_with(false)
    }

    /// The backend, recording its actions instead of running them when `dry_run` (the command
    /// line's `--dry-run`); reads still run.
    pub fn open_with(&self, dry_run: bool) -> Arc<dyn Forge> {
        match self.kind {
            ForgeKind::GitHub => {
                let mut g = github::Gh::new(&self.program, &self.dir, self.log.clone(), &self.repo)
                    .with_config_dir(self.config_dir.as_deref());
                g.runner.dry_run = dry_run;
                Arc::new(g)
            }
            ForgeKind::GitLab => {
                let mut g = gitlab::Gl::new(
                    &self.program,
                    &self.dir,
                    self.log.clone(),
                    self.host.as_deref(),
                    &self.repo,
                    self.config_dir.as_deref(),
                );
                g.runner.dry_run = dry_run;
                Arc::new(g)
            }
            ForgeKind::AzureDevOps => {
                let mut a = azure::Az::new(
                    &self.program,
                    &self.dir,
                    self.log.clone(),
                    self.host.as_deref(),
                    &self.repo,
                    self.config_dir.as_deref(),
                );
                a.runner.dry_run = dry_run;
                Arc::new(a)
            }
            ForgeKind::Gitea => {
                let mut t = gitea::Tea::new(
                    &self.program,
                    &self.dir,
                    self.log.clone(),
                    self.host.as_deref(),
                    &self.repo,
                    self.config_dir.as_deref(),
                );
                t.runner.dry_run = dry_run;
                Arc::new(t)
            }
            ForgeKind::Bitbucket => {
                let mut b = bitbucket::Bitbucket::new(
                    &self.program,
                    &self.dir,
                    self.log.clone(),
                    &self.repo,
                    self.host.as_deref(),
                );
                b.runner.dry_run = dry_run;
                Arc::new(b)
            }
            ForgeKind::Plain => Arc::new(NoForge),
        }
    }

    /// Whether the provider's CLI starts and is signed in. Reads only.
    pub async fn availability(&self) -> Availability {
        match self.kind {
            ForgeKind::GitHub => {
                github::availability_in(
                    &self.program,
                    &self.dir,
                    self.log.clone(),
                    Some(&self.repo),
                    self.config_dir.as_deref(),
                )
                .await
            }
            ForgeKind::GitLab if self.repo.is_empty() => Availability::NoProvider,
            ForgeKind::GitLab => {
                gitlab::availability_in(
                    &self.program,
                    &self.dir,
                    self.log.clone(),
                    self.host.as_deref(),
                    self.config_dir.as_deref(),
                )
                .await
            }
            ForgeKind::AzureDevOps => match azure::org_url_of(self.host.as_deref(), &self.repo) {
                Some(org) => {
                    azure::availability_in(
                        &self.program,
                        &self.dir,
                        self.log.clone(),
                        &org,
                        self.config_dir.as_deref(),
                    )
                    .await
                }
                None => Availability::NoProvider,
            },
            ForgeKind::Gitea if self.repo.is_empty() => Availability::NoProvider,
            ForgeKind::Gitea => {
                gitea::availability_in(
                    &self.program,
                    &self.dir,
                    self.log.clone(),
                    self.host.as_deref(),
                    self.config_dir.as_deref(),
                )
                .await
            }
            ForgeKind::Bitbucket => {
                bitbucket::Bitbucket::new(
                    &self.program,
                    &self.dir,
                    self.log.clone(),
                    &self.repo,
                    self.host.as_deref(),
                )
                .availability()
                .await
            }
            ForgeKind::Plain => Availability::NoProvider,
        }
    }
}

/// Sorts a failed command of `kind`'s CLI into what the UI acts on: each backend reads its own
/// CLI's phrases.
pub fn problem(kind: ForgeKind, e: &GitError) -> Problem {
    match kind {
        ForgeKind::GitHub => github::problem(e),
        ForgeKind::GitLab => gitlab::problem(e),
        ForgeKind::AzureDevOps => azure::problem(e),
        ForgeKind::Gitea => gitea::problem(e),
        ForgeKind::Bitbucket => bitbucket::problem(e),
        ForgeKind::Plain => generic_problem(e),
    }
}

/// What every backend can tell without knowing its CLI's words: it did not start, or it failed.
pub fn generic_problem(e: &GitError) -> Problem {
    match e {
        GitError::Spawn { .. } => Problem::Missing,
        GitError::Failed { stderr, .. } => Problem::Other(stderr.clone()),
        other => Problem::Other(other.to_string()),
    }
}
