//! `NoForge`: a remote with no provider (plain git over SSH or HTTPS, a local folder or `file://`
//! remote) or no remote at all. It declares no capabilities, so the UI shows git features only;
//! every provider call refuses plainly, without running anything.

use super::*;

pub struct NoForge;

fn unsupported() -> GitError {
    GitError::Other("this remote has no provider: only git features are available".into())
}

impl Forge for NoForge {
    fn kind(&self) -> ForgeKind {
        ForgeKind::Plain
    }
    fn change_requests(&self) -> crate::forge::ForgeFuture<'_, Vec<ChangeRequest>> {
        Box::pin(async move { Ok(Vec::new()) })
    }
    fn change_request(&self, _: u64) -> crate::forge::ForgeFuture<'_, ChangeRequestDetail> {
        Box::pin(async move { Err(unsupported()) })
    }
    fn checks(&self, _: u64) -> crate::forge::ForgeFuture<'_, Vec<Check>> {
        Box::pin(async move { Ok(Vec::new()) })
    }
    fn runs<'a>(&'a self, _: &'a str, _: &'a str) -> crate::forge::ForgeFuture<'a, Vec<CheckRun>> {
        Box::pin(async move { Ok(Vec::new()) })
    }
    fn issues(&self) -> crate::forge::ForgeFuture<'_, Vec<Issue>> {
        Box::pin(async move { Ok(Vec::new()) })
    }
    fn releases(&self) -> crate::forge::ForgeFuture<'_, Vec<Release>> {
        Box::pin(async move { Ok(Vec::new()) })
    }
    fn default_branch(&self) -> crate::forge::ForgeFuture<'_, String> {
        Box::pin(async move { Err(unsupported()) })
    }
    fn create_change_request<'a>(
        &'a self,
        _: &'a NewChangeRequest,
    ) -> crate::forge::ForgeFuture<'a, String> {
        Box::pin(async move { Err(unsupported()) })
    }
    fn checkout(&self, _: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { Err(unsupported()) })
    }
    fn merge(&self, _: u64, _: MergeMethod, _: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { Err(unsupported()) })
    }
    fn set_draft(&self, _: u64, _: bool) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { Err(unsupported()) })
    }
    fn comment<'a>(&'a self, _: u64, _: &'a str) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move { Err(unsupported()) })
    }
    fn review<'a>(
        &'a self,
        _: u64,
        _: ReviewKind,
        _: &'a str,
    ) -> crate::forge::ForgeFuture<'a, ()> {
        Box::pin(async move { Err(unsupported()) })
    }
    fn rerun_failed(&self, _: u64) -> crate::forge::ForgeFuture<'_, ()> {
        Box::pin(async move { Err(unsupported()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn no_forge_runs_nothing_and_refuses_plainly() {
        let log = CommandLog::default();
        let tmp = tempfile::tempdir().unwrap();
        let t = Target {
            kind: ForgeKind::Plain,
            program: tmp.path().join("no-such-cli"),
            dir: tmp.path().to_path_buf(),
            log: log.clone(),
            repo: String::new(),
            host: None,
            config_dir: None,
        };
        assert_eq!(t.availability().wait(), Availability::NoProvider);
        let f = t.open();
        assert_eq!(f.kind(), ForgeKind::Plain);
        assert!(!f.capabilities().any());
        assert!(f.change_requests().wait().unwrap().is_empty());
        assert!(f.issues().wait().unwrap().is_empty());
        assert!(f.checks(1).wait().unwrap().is_empty());
        assert!(f.runs("main", "abc").wait().unwrap().is_empty());
        assert!(f.checkout(1).wait().is_err());
        assert!(f.merge(1, MergeMethod::Merge, false).wait().is_err());
        assert!(f.create_change_request(&Default::default()).wait().is_err());
        assert_eq!(log.len(), 0, "plain git runs no provider command");
    }

    #[test]
    fn repos_with_no_remote_a_folder_remote_or_a_bare_server_are_plain_git() {
        let tmp = tempfile::tempdir().unwrap();
        let (bare, work) = (tmp.path().join("srv.git"), tmp.path().join("work"));
        std::fs::create_dir_all(&work).unwrap();
        git(tmp.path(), &["init", "-q", "--bare", "srv.git"]);
        init(&work);
        let repo = user_repo(&work);
        let none = Default::default();
        assert_eq!(
            repo.origin_forge(&none).wait(),
            RemoteForge::default_plain()
        );
        assert!(repo.github_repo().wait().is_none());

        git(&work, &["remote", "add", "origin", bare.to_str().unwrap()]);
        assert_eq!(repo.origin_forge(&none).wait().kind, ForgeKind::Plain);
        git(
            &work,
            &[
                "remote",
                "add",
                "server",
                "ssh://git@git.example.org/srv/r.git",
            ],
        );
        git(&work, &["remote", "add", "hub", "git@github.com:o/r.git"]);
        let all = repo.remote_forges(&none).wait();
        let kind = |n: &str| all.iter().find(|(r, _)| r == n).unwrap().1.kind;
        assert_eq!(kind("origin"), ForgeKind::Plain);
        assert_eq!(kind("server"), ForgeKind::Plain);
        assert_eq!(kind("hub"), ForgeKind::GitHub, "a provider per remote");
    }
}
