//! `FakeForge`: an in-memory [`Forge`] for tests of code that talks to any provider (views'
//! pure parts, the command line, AI tasks). It answers from what the test put in, records every
//! call, and runs nothing. Each real backend is tested with its own fake CLI (`FakeGh`); the
//! [`contract`] scenarios run against all of them.

use std::sync::Mutex;

use super::*;
use crate::git::Wait as _;

#[derive(Default)]
pub struct FakeForge {
    pub caps: Option<Capabilities>,
    pub change_requests: Vec<ChangeRequest>,
    pub issues: Vec<Issue>,
    pub review_comments: Vec<ReviewComment>,
    /// Change requests' full views, by number.
    pub details: Vec<ChangeRequestDetail>,
    pub default_branch: String,
    /// Pictures it owns, by address, with their bytes.
    pub pictures: Vec<(String, Vec<u8>)>,
    /// What can be started by hand.
    pub workflows: Vec<Workflow>,
    /// Why starting a run is refused, when it is.
    pub start_refused: Option<String>,
    /// What forking gives; refused without one.
    pub fork: Option<crate::forge::types::Fork>,
    /// Every call, `name args`, in order.
    pub calls: Mutex<Vec<String>>,
}

impl FakeForge {
    pub fn new(caps: Capabilities) -> Self {
        Self {
            caps: Some(caps),
            default_branch: "main".into(),
            ..Default::default()
        }
    }

    fn note(&self, c: String) {
        self.calls.lock().unwrap().push(c);
    }

    fn act(&self, allowed: bool, c: String) -> Result<(), GitError> {
        self.note(c);
        if allowed {
            Ok(())
        } else {
            Err(GitError::Other("not supported".into()))
        }
    }

    pub fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl Forge for FakeForge {
    fn kind(&self) -> ForgeKind {
        ForgeKind::GitHub
    }
    fn capabilities(&self) -> Capabilities {
        self.caps.unwrap_or(Capabilities::ALL)
    }
    fn fork(&self) -> crate::forge::ForgeFuture<'_, crate::forge::types::Fork> {
        Box::pin(async move {
            self.note("fork".into());
            let fork = self.fork.clone();
            fork.ok_or_else(|| GitError::Other("not supported".into()))
        })
    }
    fn owns_picture(&self, url: &str) -> bool {
        self.pictures.iter().any(|(u, _)| u == url)
    }
    fn picture<'a>(&'a self, url: &'a str) -> crate::forge::ForgeFuture<'a, Vec<u8>> {
        Box::pin(async move {
            self.note(format!("picture {url}"));
            self.pictures
                .iter()
                .find(|(u, _)| u == url)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| GitError::Other("no such picture".into()))
        })
    }
    fn change_requests(&self) -> crate::forge::ForgeFuture<'_, Vec<ChangeRequest>> {
        Box::pin(async move {
            self.note("change_requests".into());
            Ok(if self.capabilities().change_requests {
                self.change_requests.clone()
            } else {
                Vec::new()
            })
        })
    }
    fn change_request(&self, number: u64) -> crate::forge::ForgeFuture<'_, ChangeRequestDetail> {
        Box::pin(async move {
            self.note(format!("change_request {number}"));
            self.details
                .iter()
                .find(|d| d.number == number)
                .cloned()
                .ok_or_else(|| GitError::Other(format!("no change request {number}")))
        })
    }
    fn checks(&self, number: u64) -> crate::forge::ForgeFuture<'_, Vec<Check>> {
        Box::pin(async move {
            self.note(format!("checks {number}"));
            Ok(Vec::new())
        })
    }
    fn runs<'a>(
        &'a self,
        branch: &'a str,
        head: &'a str,
    ) -> crate::forge::ForgeFuture<'a, Vec<CheckRun>> {
        Box::pin(async move {
            self.note(format!("runs {branch} {head}"));
            Ok(Vec::new())
        })
    }
    fn issues(&self) -> crate::forge::ForgeFuture<'_, Vec<Issue>> {
        Box::pin(async move {
            self.note("issues".into());
            Ok(if self.capabilities().issues {
                self.issues.clone()
            } else {
                Vec::new()
            })
        })
    }
    fn releases(&self) -> crate::forge::ForgeFuture<'_, Vec<Release>> {
        Box::pin(async move {
            self.note("releases".into());
            Ok(Vec::new())
        })
    }
    fn default_branch(&self) -> crate::forge::ForgeFuture<'_, String> {
        Box::pin(async move {
            self.note("default_branch".into());
            Ok(self.default_branch.clone())
        })
    }
    fn create_change_request<'a>(
        &'a self,
        new: &'a NewChangeRequest,
    ) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move {
            self.act(
                self.capabilities().change_requests,
                format!("create {} -> {}", new.head, new.base),
            )?;
            Ok("https://example.invalid/change/1".into())
        })
    }
    fn checkout(&self, number: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.act(
                self.capabilities().change_requests,
                format!("checkout {number}"),
            )
        })
    }
    fn merge(&self, number: u64, _: MergeMethod, _: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { self.act(self.capabilities().merge, format!("merge {number}")) })
    }
    fn set_draft(&self, number: u64, draft: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move {
            self.act(
                self.capabilities().drafts,
                format!("draft {number} {draft}"),
            )
        })
    }
    fn comment<'a>(&'a self, number: u64, _: &'a str) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            self.act(
                self.capabilities().change_requests,
                format!("comment {number}"),
            )
        })
    }
    fn review<'a>(
        &'a self,
        number: u64,
        _: ReviewKind,
        _: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move { self.act(self.capabilities().reviews, format!("review {number}")) })
    }
    fn rerun_failed(&self, run_id: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(
            async move { self.act(self.capabilities().check_reruns, format!("rerun {run_id}")) },
        )
    }
    fn workflows<'a>(&'a self, on: &'a str) -> crate::forge::ForgeFuture<'a, Vec<Workflow>> {
        Box::pin(async move {
            self.note(format!("workflows {on}"));
            Ok(if self.capabilities().start_runs {
                self.workflows.clone()
            } else {
                Vec::new()
            })
        })
    }
    fn start_run<'a>(&'a self, new: &'a NewRun) -> crate::forge::ForgeFuture<'a, StartedRun> {
        Box::pin(async move {
            let values: Vec<String> = new
                .values
                .iter()
                .map(|v| format!(" {}={}", v.name, v.value))
                .collect();
            self.act(
                self.capabilities().start_runs,
                format!(
                    "start {} on {}{}",
                    new.workflow.name,
                    new.on,
                    values.concat()
                ),
            )?;
            if let Some(stderr) = self.start_refused.clone() {
                return Err(GitError::Failed {
                    command: "gh api repos/o/r/actions/workflows/11/dispatches -X POST".into(),
                    code: Some(1),
                    stderr,
                });
            }
            Ok(StartedRun {
                id: Some(77),
                url: "https://example.invalid/runs/77".into(),
            })
        })
    }
    fn review_comments(&self, number: u64) -> crate::forge::ForgeFuture<'_, Vec<ReviewComment>> {
        Box::pin(async move {
            self.note(format!("review_comments {number}"));
            Ok(if self.capabilities().inline_comments {
                self.review_comments.clone()
            } else {
                Vec::new()
            })
        })
    }
    fn add_review_comment<'a>(
        &'a self,
        number: u64,
        c: &'a NewReviewComment,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            self.act(
                self.capabilities().inline_comments,
                format!("line_comment {number} {}:{}", c.path, c.line),
            )
        })
    }
    fn reply_review_comment<'a>(
        &'a self,
        number: u64,
        to: &'a ReviewComment,
        _body: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move {
            self.act(
                self.capabilities().review_replies,
                format!("reply {number} {}", to.id),
            )
        })
    }
}

/// The shared contract every backend keeps, given a forge whose reads have answers ready:
/// - reads never fail for want of a feature: a missing capability reads as empty;
/// - an action the backend does not declare is refused with an error, never silently done;
/// - an action it does declare goes through.
pub fn contract(f: &dyn Forge) {
    let c = f.capabilities();
    let crs = f
        .change_requests()
        .wait()
        .expect("listing change requests never fails");
    if !c.change_requests {
        assert!(crs.is_empty(), "no change requests without the capability");
        assert!(f.checkout(1).wait().is_err(), "checkout refused");
        assert!(f.create_change_request(&Default::default()).wait().is_err());
    } else {
        assert!(f.checkout(1).wait().is_ok(), "checkout goes through");
    }
    let issues = f.issues().wait().expect("listing issues never fails");
    if !c.issues {
        assert!(issues.is_empty());
    }
    assert!(
        f.checks(1).wait().is_ok(),
        "checks of an unknown change read as none"
    );
    assert!(f.runs("main", "0000").wait().is_ok());
    assert_eq!(
        f.merge(1, MergeMethod::Merge, false).wait().is_ok(),
        c.merge,
        "merge"
    );
    if !c.drafts {
        // A provider that keeps drafts in the title reads the change first,
        // so only the refusal is part of the contract.
        assert!(f.set_draft(1, false).wait().is_err(), "draft");
    }
    assert_eq!(
        f.review(1, ReviewKind::Approve, "").wait().is_ok(),
        c.reviews,
        "review"
    );
    assert_eq!(f.rerun_failed(1).wait().is_ok(), c.check_reruns, "re-run");
    if !c.start_runs {
        let none = f.workflows("main").wait().expect("listing never fails");
        assert!(none.is_empty(), "nothing to start without the capability");
        assert!(f.start_run(&NewRun::default()).wait().is_err(), "start");
    }
    assert!(
        f.review_comments(1).wait().is_ok(),
        "line comments read as none"
    );
    if !c.inline_comments {
        assert!(
            f.add_review_comment(1, &Default::default()).wait().is_err(),
            "a line comment is refused without the capability"
        );
    }
    if !c.review_replies {
        assert!(
            f.reply_review_comment(1, &Default::default(), "x")
                .wait()
                .is_err(),
            "a reply is refused without the capability"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::github::fake::FakeGh;

    #[test]
    fn github_through_its_fake_cli_keeps_the_contract() {
        let fake = FakeGh::new();
        fake.answer("pr-list", include_str!("github/fixtures/pr_list.json"));
        fake.answer(
            "issue-list",
            include_str!("github/fixtures/issue_list.json"),
        );
        let t = Target {
            kind: ForgeKind::GitHub,
            program: fake.program.clone(),
            dir: fake.dir.path().to_path_buf(),
            log: CommandLog::default(),
            repo: "o/r".into(),
            host: None,
            config_dir: None,
        };
        let f = t.open();
        contract(f.as_ref());
        assert_eq!(f.change_requests().wait().unwrap().len(), 4);
        assert!(
            !t.log.is_empty()
                && fake
                    .calls()
                    .iter()
                    .all(|c| c.contains("o/r") || c.contains("owner=o"))
        );
    }

    #[test]
    fn gitlab_through_its_fake_cli_keeps_the_contract() {
        use crate::forge::gitlab::fake::FakeGlab;
        let fake = FakeGlab::new();
        fake.answer("mr-list", include_str!("gitlab/fixtures/mr_list.json"));
        fake.answer(
            "issue-list",
            include_str!("gitlab/fixtures/issue_list.json"),
        );
        let t = Target {
            kind: ForgeKind::GitLab,
            program: fake.program.clone(),
            dir: fake.dir.path().to_path_buf(),
            log: CommandLog::default(),
            repo: "g/sub/p".into(),
            host: Some("gitlab.example.org".into()),
            config_dir: None,
        };
        let f = t.open();
        assert!(!f.capabilities().browser_signin && f.capabilities().token_signin);
        contract(f.as_ref());
        assert_eq!(f.change_requests().wait().unwrap().len(), 2);
        assert!(!t.log.is_empty());
        assert!(
            fake.calls()
                .iter()
                .all(|c| c.contains("g/sub/p") || c.contains("g%2Fsub%2Fp"))
        );
        assert!(fake.hosts().iter().all(|h| h == "hgitlab.example.org"));
    }

    #[test]
    fn azure_devops_through_its_fake_cli_keeps_the_contract() {
        use crate::forge::azure::fake::FakeAz;
        let fake = FakeAz::new();
        fake.answer("repos-pr-list", include_str!("azure/fixtures/pr_list.json"));
        fake.answer(
            "boards-query---wiql",
            include_str!("azure/fixtures/work_items.json"),
        );
        let t = Target {
            kind: ForgeKind::AzureDevOps,
            program: fake.program.clone(),
            dir: fake.dir.path().to_path_buf(),
            log: CommandLog::default(),
            repo: "contoso/Web/app".into(),
            host: Some("dev.azure.com".into()),
            config_dir: None,
        };
        let f = t.open();
        let c = f.capabilities();
        assert!(c.token_signin && !c.browser_signin && !c.releases && !c.check_reruns);
        contract(f.as_ref());
        assert_eq!(f.change_requests().wait().unwrap().len(), 2);
        assert_eq!(f.issues().wait().unwrap().len(), 2);
        assert!(
            fake.calls()
                .iter()
                .all(|c| c.contains("https://dev.azure.com/contoso")
                    || c.starts_with("repos pr checkout"))
        );
    }

    #[test]
    fn gitea_through_its_fake_cli_keeps_the_contract() {
        use crate::forge::gitea::fake::FakeTea;
        let fake = FakeTea::new();
        fake.answer("login-list", include_str!("gitea/fixtures/login_list.json"));
        fake.answer("pulls-list", include_str!("gitea/fixtures/pulls_list.json"));
        fake.answer(
            "issues-list",
            include_str!("gitea/fixtures/issues_list.json"),
        );
        let t = Target {
            kind: ForgeKind::Gitea,
            program: fake.program.clone(),
            dir: fake.dir.path().to_path_buf(),
            log: CommandLog::default(),
            repo: "o/r".into(),
            host: Some("codeberg.org".into()),
            config_dir: None,
        };
        let f = t.open();
        let c = f.capabilities();
        assert!(c.change_requests && c.issues && c.releases && c.reviews && c.merge);
        assert!(c.drafts && !c.checks && !c.token_signin && !c.browser_signin);
        contract(f.as_ref());
        assert_eq!(f.change_requests().wait().unwrap().len(), 2);
        assert!(
            fake.calls()
                .iter()
                .filter(|c| !c.starts_with("login list"))
                .all(|c| c.contains("--repo o/r"))
        );
        assert!(matches!(
            t.availability().wait(),
            Availability::Ready { .. }
        ));
    }

    #[test]
    fn plain_git_keeps_the_contract() {
        let t = tempfile::tempdir().unwrap();
        let target = Target {
            kind: ForgeKind::Plain,
            program: t.path().join("none"),
            dir: t.path().to_path_buf(),
            log: CommandLog::default(),
            repo: String::new(),
            host: None,
            config_dir: None,
        };
        contract(target.open().as_ref());
        assert_eq!(target.log.len(), 0);
    }

    #[test]
    fn the_fake_keeps_the_contract_whatever_it_declares() {
        contract(&FakeForge::new(Capabilities::ALL));
        contract(&FakeForge::new(Capabilities::NONE));
        let partial = Capabilities {
            drafts: false,
            merge: false,
            check_reruns: false,
            ..Capabilities::ALL
        };
        let f = FakeForge::new(partial);
        contract(&f);
        assert!(
            f.calls().contains(&"merge 1".to_string()),
            "refusals are recorded too"
        );
    }

    #[test]
    fn every_backend_opens_and_declares_what_it_does() {
        for kind in ForgeKind::ALL {
            let t = tempfile::tempdir().unwrap();
            let target = Target {
                kind,
                program: t.path().join("none"),
                dir: t.path().to_path_buf(),
                log: CommandLog::default(),
                repo: if kind == ForgeKind::AzureDevOps {
                    "org/project/r".into()
                } else {
                    "o/r".into()
                },
                host: None,
                config_dir: None,
            };
            assert_eq!(target.open().kind(), kind);
            assert_eq!(target.open().capabilities(), kind.capabilities());
            assert_eq!(ForgeKind::from_key(kind.key()), Some(kind));
        }
    }
}
