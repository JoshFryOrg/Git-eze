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
    fn change_requests(&self) -> Result<Vec<ChangeRequest>, GitError> {
        Ok(Vec::new())
    }
    fn change_request(&self, _: u64) -> Result<ChangeRequestDetail, GitError> {
        Err(unsupported())
    }
    fn checks(&self, _: u64) -> Result<Vec<Check>, GitError> {
        Ok(Vec::new())
    }
    fn runs(&self, _: &str, _: &str) -> Result<Vec<CheckRun>, GitError> {
        Ok(Vec::new())
    }
    fn issues(&self) -> Result<Vec<Issue>, GitError> {
        Ok(Vec::new())
    }
    fn releases(&self) -> Result<Vec<Release>, GitError> {
        Ok(Vec::new())
    }
    fn default_branch(&self) -> Result<String, GitError> {
        Err(unsupported())
    }
    fn create_change_request(&self, _: &NewChangeRequest) -> Result<String, GitError> {
        Err(unsupported())
    }
    fn checkout(&self, _: u64) -> Result<(), GitError> {
        Err(unsupported())
    }
    fn merge(&self, _: u64, _: MergeMethod, _: bool) -> Result<(), GitError> {
        Err(unsupported())
    }
    fn set_draft(&self, _: u64, _: bool) -> Result<(), GitError> {
        Err(unsupported())
    }
    fn comment(&self, _: u64, _: &str) -> Result<(), GitError> {
        Err(unsupported())
    }
    fn review(&self, _: u64, _: ReviewKind, _: &str) -> Result<(), GitError> {
        Err(unsupported())
    }
    fn rerun_failed(&self, _: u64) -> Result<(), GitError> {
        Err(unsupported())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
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
        assert_eq!(t.availability(), Availability::NoProvider);
        let f = t.open();
        assert_eq!(f.kind(), ForgeKind::Plain);
        assert!(!f.capabilities().any());
        assert!(f.change_requests().unwrap().is_empty());
        assert!(f.issues().unwrap().is_empty());
        assert!(f.checks(1).unwrap().is_empty());
        assert!(f.runs("main", "abc").unwrap().is_empty());
        assert!(f.checkout(1).is_err());
        assert!(f.merge(1, MergeMethod::Merge, false).is_err());
        assert!(f.create_change_request(&Default::default()).is_err());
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
