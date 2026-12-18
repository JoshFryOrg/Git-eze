//! Per-repository sign-in hints and commit identity (phase 13d). This module never sees a password:
//! it only writes, through the user's `git config --local`, which saved login the user's own
//! credential helper should pick for this repository (`credential.<url>.username`, and
//! `credential.useHttpPath` when two logins share one host), and the repository's own
//! `user.name` / `user.email`. Everything is in the repository's local config, so the user's other
//! repositories and global config are untouched.

use super::repo::Repo;
use super::{GitError, Mode};

/// What this repository's local config says about who signs in and who commits.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LocalSignin {
    /// origin's URL, when there is one.
    pub remote_url: Option<String>,
    /// The `scheme://host` the credential settings are keyed by (https remotes only).
    pub credential_url: Option<String>,
    /// `credential.<url>.username` in the local config.
    pub username: Option<String>,
    /// `credential.useHttpPath` in the local config is `true`.
    pub use_http_path: bool,
    /// `user.name` / `user.email` set in the local config (not the global ones).
    pub user_name: Option<String>,
    pub user_email: Option<String>,
}

/// The `scheme://host[:port]` part of an http(s) remote URL, without any user name in it; `None`
/// for ssh and file remotes, which do not use a credential helper.
pub fn credential_url(remote: &str) -> Option<String> {
    let (scheme, rest) = remote.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("https") && !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = rest.split('/').next()?;
    let host = authority.rsplit('@').next()?;
    if host.is_empty() {
        return None;
    }
    Some(format!("{}://{}", scheme.to_ascii_lowercase(), host))
}

pub fn username_key(url: &str) -> String {
    format!("credential.{url}.username")
}

pub const USE_HTTP_PATH_KEY: &str = "credential.useHttpPath";

fn v(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

/// `git config --local -- <key> <value>`: always the local config, the value after `--`.
pub fn set_args(key: &str, value: &str) -> Vec<String> {
    v(&["config", "--local", "--", key, value])
}

/// `git config --local --unset-all -- <key>` (exit 5 means it was not set).
pub fn unset_args(key: &str) -> Vec<String> {
    v(&["config", "--local", "--unset-all", "--", key])
}

/// `git config --local --get -- <key>` (exit 1 means not set).
pub fn get_args(key: &str) -> Vec<String> {
    v(&["config", "--local", "--get", "--", key])
}

/// One change to the local config: set a value, or remove it when `None` or blank.
pub fn change_args(key: &str, value: Option<&str>) -> Vec<String> {
    match value.map(str::trim).filter(|s| !s.is_empty()) {
        Some(val) => set_args(key, val),
        None => unset_args(key),
    }
}

impl Repo {
    async fn local_get(&self, key: &str) -> Result<Option<String>, GitError> {
        let out = self
            .git
            .run_accepting_with_input_async(get_args(key), Mode::Background, None, &[0, 1])
            .await?;
        let s = String::from_utf8_lossy(&out).trim().to_string();
        Ok((!s.is_empty()).then_some(s))
    }

    /// Reads the repository's own sign-in and identity settings.
    pub async fn local_signin(&self) -> Result<LocalSignin, GitError> {
        let remote_url = self.local_get("remote.origin.url").await?;
        let credential_url = remote_url.as_deref().and_then(|url| {
            credential_url(url).or_else(|| {
                let (host, _) = crate::forge::remote::host_and_path(url)?;
                (host == "bitbucket.org").then(|| "https://bitbucket.org".into())
            })
        });
        let username = match &credential_url {
            Some(u) => self.local_get(&username_key(u)).await?,
            None => None,
        };
        Ok(LocalSignin {
            use_http_path: self
                .local_get(USE_HTTP_PATH_KEY)
                .await?
                .is_some_and(|v| v.eq_ignore_ascii_case("true")),
            user_name: self.local_get("user.name").await?,
            user_email: self.local_get("user.email").await?,
            remote_url,
            credential_url,
            username,
        })
    }

    /// Sets (or, when blank, removes) one local config value through the user's git.
    pub async fn set_local(&self, key: &str, value: Option<&str>) -> Result<(), GitError> {
        self.git
            .run_accepting_with_input_async(change_args(key, value), Mode::User, None, &[0, 5])
            .await
            .map(|_| ())
    }

    /// Which saved login the credential helper uses for `url` in this repository, and whether it
    /// tells logins apart by the repository's path on the host.
    pub async fn set_credential_login(
        &self,
        url: &str,
        username: Option<&str>,
        use_http_path: bool,
    ) -> Result<(), GitError> {
        self.set_local(&username_key(url), username).await?;
        self.set_local(USE_HTTP_PATH_KEY, use_http_path.then_some("true"))
            .await
    }

    /// This repository's own commit identity; blank removes it (the global one applies again).
    pub async fn set_identity(
        &self,
        name: Option<&str>,
        email: Option<&str>,
    ) -> Result<(), GitError> {
        self.set_local("user.name", name).await?;
        self.set_local("user.email", email).await
    }
}

#[cfg(test)]
mod tests {
    use super::super::repo::testutil;
    use super::*;
    use crate::git::Wait;

    #[test]
    fn bitbucket_ssh_uses_the_https_account_hint_for_api_calls() {
        let tmp = tempfile::tempdir().unwrap();
        testutil::init(tmp.path());
        let repo = testutil::user_repo(tmp.path());
        repo.set_local("remote.origin.url", Some("git@bitbucket.org:team/repo.git"))
            .wait()
            .unwrap();
        repo.set_credential_login("https://bitbucket.org", Some("alice"), false)
            .wait()
            .unwrap();
        let signin = repo.local_signin().wait().unwrap();
        assert_eq!(
            signin.credential_url.as_deref(),
            Some("https://bitbucket.org")
        );
        assert_eq!(signin.username.as_deref(), Some("alice"));
    }

    #[test]
    fn credential_url_is_scheme_and_host_of_http_remotes() {
        assert_eq!(
            credential_url("https://github.com/o/r.git").as_deref(),
            Some("https://github.com")
        );
        assert_eq!(
            credential_url("HTTPS://me@git.example.com:8443/a/b").as_deref(),
            Some("https://git.example.com:8443")
        );
        assert_eq!(credential_url("git@github.com:o/r.git"), None);
        assert_eq!(credential_url("ssh://git@github.com/o/r"), None);
        assert_eq!(credential_url("file:///tmp/r"), None);
    }

    #[test]
    fn argv_is_local_only_with_values_after_the_separator() {
        assert_eq!(
            change_args("credential.https://github.com.username", Some(" -me ")),
            vec![
                "config",
                "--local",
                "--",
                "credential.https://github.com.username",
                "-me"
            ]
        );
        assert_eq!(
            change_args("user.name", Some("  ")),
            vec!["config", "--local", "--unset-all", "--", "user.name"]
        );
        for a in [set_args("k", "v"), unset_args("k"), get_args("k")] {
            assert_eq!(a[1], "--local");
            assert!(!a.iter().any(|x| x == "--global" || x == "--system"));
        }
    }

    #[test]
    fn writes_land_in_the_local_config_and_clear_again() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("r");
        std::fs::create_dir(&dir).unwrap();
        testutil::init(&dir);
        testutil::git(
            &dir,
            &["remote", "add", "origin", "https://github.com/o/r.git"],
        );
        let repo = testutil::user_repo(&dir);
        let s = repo.local_signin().wait().unwrap();
        assert_eq!(s.credential_url.as_deref(), Some("https://github.com"));
        assert_eq!(s.username, None);
        assert!(!s.use_http_path);
        repo.set_credential_login("https://github.com", Some("work"), true)
            .wait()
            .unwrap();
        repo.set_identity(Some("Work Me"), Some("me@work.example"))
            .wait()
            .unwrap();
        let s = repo.local_signin().wait().unwrap();
        assert_eq!(s.username.as_deref(), Some("work"));
        assert!(s.use_http_path);
        assert_eq!(s.user_name.as_deref(), Some("Work Me"));
        assert_eq!(s.user_email.as_deref(), Some("me@work.example"));
        let cfg = std::fs::read_to_string(dir.join(".git").join("config")).unwrap();
        assert!(cfg.contains("username = work"), "{cfg}");
        // Clearing twice is fine (git's "not set" exit is accepted).
        for _ in 0..2 {
            repo.set_credential_login("https://github.com", None, false)
                .wait()
                .unwrap();
            repo.set_identity(None, None).wait().unwrap();
        }
        let s = repo.local_signin().wait().unwrap();
        assert_eq!(s.username, None);
        assert!(!s.use_http_path);
        assert_eq!(s.user_name, None);
    }
}
