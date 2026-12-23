//! Where a plain push goes. Git's settings can send one somewhere other than the branch's own
//! place on its server, or to more than one place, or make it overwrite what is there. Something
//! that says beforehand where a push goes (`app::flows::plan`) must know when they do.

use super::repo::Repo;
use super::{GitError, Mode};

/// The settings that change where a push goes, as `git config` lists them (the last one wins).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PushConfig(Vec<(String, String)>);

impl PushConfig {
    /// Parses `git config -z --get-regexp`: `key\nvalue`, or a key alone (meaning true).
    pub fn parse(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let entries = text.split('\0').filter(|e| !e.is_empty());
        Self(
            entries
                .map(|e| e.split_once('\n').unwrap_or((e, "true")))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        )
    }

    fn get(&self, key: &str) -> Option<&str> {
        let found = self.0.iter().rev().find(|(k, _)| k == key);
        found.map(|(_, v)| v.as_str())
    }

    /// Whether naming what to push to `remote` pushes that and nothing else: no `mirror`, and no
    /// `push` lines of its own, which can rename or force what is named.
    pub fn as_named(&self, remote: &str) -> bool {
        let mirror = self.get(&format!("remote.{remote}.mirror"));
        mirror.is_none_or(|m| matches!(m, "false" | "no" | "off" | "0"))
            && self.get(&format!("remote.{remote}.push")).is_none()
    }

    /// Whether `git push` alone on `branch` goes to the branch it follows, `there` on `remote`,
    /// and nowhere else.
    pub fn to_upstream(&self, branch: &str, (remote, there): (&str, &str)) -> bool {
        let own = self.get(&format!("branch.{branch}.pushremote"));
        let to = own.or(self.get("remote.pushdefault")).unwrap_or(remote);
        let by_name = match self.get("push.default").unwrap_or("simple") {
            "upstream" | "tracking" => true,
            "simple" | "current" => branch == there,
            _ => false,
        };
        to == remote && by_name && self.as_named(remote)
    }
}

impl Repo {
    pub async fn push_config(&self) -> Result<PushConfig, GitError> {
        const KEYS: &str = r"^(push\.default|remote\.pushdefault|remote\..+\.(push|mirror)|branch\..+\.pushremote)$";
        // Exit 1 means none is set.
        let out = self.git.run_accepting_with_input_async(
            ["config", "-z", "--get-regexp", KEYS],
            Mode::Background,
            None,
            &[0, 1],
        );
        Ok(PushConfig::parse(&out.await?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn settings_that_send_a_push_elsewhere_are_seen() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let repo = user_repo(tmp.path());
        let own = |there: &str| {
            let c = repo.push_config().wait().unwrap();
            c.to_upstream("Main", ("origin", there))
        };
        assert!(own("Main"));
        assert!(!own("other"), "git refuses it by default");
        for (key, value, same, other) in [
            ("push.default", "upstream", true, true),
            ("push.default", "current", true, false),
            ("push.default", "matching", false, false),
            ("push.default", "nothing", false, false),
            ("remote.pushDefault", "fork", false, false),
            ("remote.pushDefault", "origin", true, false),
            ("branch.Main.pushRemote", "fork", false, false),
            ("branch.other.pushRemote", "fork", true, false),
            ("remote.origin.mirror", "true", false, false),
            ("remote.origin.mirror", "false", true, false),
            (
                "remote.origin.push",
                "+refs/heads/*:refs/heads/*",
                false,
                false,
            ),
            ("remote.fork.push", "HEAD", true, false),
        ] {
            git(tmp.path(), &["config", key, value]);
            assert_eq!((own("Main"), own("other")), (same, other), "{key} {value}");
            git(tmp.path(), &["config", "--unset", key]);
        }
    }

    #[test]
    fn what_is_named_is_all_that_goes_unless_the_remote_says_otherwise() {
        let c = PushConfig::parse(b"remote.a.mirror\0remote.b.push\nHEAD\0remote.c.mirror\nno\0");
        let named: Vec<_> = ["a", "b", "c", "d"].map(|r| c.as_named(r)).to_vec();
        assert_eq!(named, [false, false, true, true]);
    }
}
