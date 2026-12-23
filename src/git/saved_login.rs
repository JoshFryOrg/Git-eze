//! A name and a password (or token) for an HTTPS remote, handed to the user's own git to keep:
//! `git credential approve` on standard input. The app keeps no copy. The text is in a
//! [`Secret`], goes nowhere else, and git's own words about it are thrown away
//! (`runner::Credential`). Used by the sign-in dialog and by `git-eze-cli account git-save`.

use super::problem::{Problem, classify};
use super::repo::Repo;
use super::runner::{Credential, Runner};
use super::{GitError, Mode};
use crate::secret::{Secret, wipe};

/// Where a saved login is for: one HTTPS remote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    /// The remote's name, or its address for a clone that has no repository yet.
    pub remote: String,
    /// `scheme://host[:port]`, what git keys its credential settings by.
    pub url: String,
    pub host: String,
    pub path: String,
    /// The user name written in the address, which git then insists on.
    pub user: Option<String>,
}

impl Target {
    /// `None` for anything but HTTPS: SSH needs no password, and plain HTTP would send it in
    /// the open.
    pub fn new(remote: &str, address: &str) -> Option<Self> {
        let url = super::credentials::credential_url(address)?;
        let host = url.strip_prefix("https://")?.to_string();
        let rest = address.split_once("://")?.1;
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        let user = authority
            .rsplit_once('@')
            .map(|(u, _)| u.split(':').next().unwrap_or(u))
            .filter(|u| !u.is_empty())
            .map(str::to_string);
        Some(Self {
            remote: remote.to_string(),
            url,
            host,
            path: path.to_string(),
            user,
        })
    }

    /// The host without its port, for the provider tables.
    fn name(&self) -> String {
        let h = self.host.split(':').next().unwrap_or(&self.host);
        h.to_ascii_lowercase()
    }

    /// Whether this host is known to turn down an account password for git and take a token
    /// only. Checked 2026-12-22: GitHub since 2021-08-13 (docs.github.com, "Password-based
    /// authentication for Git has been removed"), Bitbucket Cloud (support.atlassian.com, API
    /// tokens), Azure DevOps since 2020-03-02 (learn.microsoft.com, alternate credentials).
    /// GitLab and Codeberg refuse one only for accounts with two-step sign-in.
    pub fn tokens_only(&self) -> bool {
        let h = self.name();
        let is = |d: &str| h == d || h.ends_with(&format!(".{d}"));
        is("github.com")
            || is("ghe.com")
            || is("bitbucket.org")
            || is("dev.azure.com")
            || is("visualstudio.com")
    }

    /// The user name a host wants beside a token when it is the same for everyone.
    pub fn token_user(&self) -> Option<&'static str> {
        // Bitbucket Cloud's fixed name for API tokens.
        (self.name() == "bitbucket.org").then_some("x-bitbucket-api-token-auth")
    }

    /// What `git credential` reads: git leaves the path out itself unless
    /// `credential.useHttpPath` asks for it.
    fn describe(&self, user: Option<&str>, secret: Option<&Secret>) -> Vec<u8> {
        let (scheme, host) = self.url.split_once("://").unwrap_or(("https", &self.host));
        let mut out = format!("protocol={scheme}\nhost={host}\npath={}\n", self.path).into_bytes();
        if let Some(u) = user {
            out.extend_from_slice(format!("username={u}\n").as_bytes());
        }
        if let Some(s) = secret {
            // Reserved first, so the secret is not left behind in a buffer that grew.
            out.reserve_exact(s.expose().len() + 16);
            out.extend_from_slice(b"password=");
            out.extend_from_slice(s.expose().as_bytes());
            out.push(b'\n');
        }
        out.push(b'\n');
        out
    }
}

/// What the user's git does with a login it is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keeper {
    /// No credential helper is set up: git would forget it at once.
    Nobody,
    /// `store`: a plain text file in the home folder.
    PlainFile,
    /// `cache`: in memory, for a while.
    Memory,
    /// Any other helper (the system's own password store).
    Helper,
}

impl Keeper {
    /// Reads a `credential.helper` value; an empty one switches helpers off.
    fn of(helper: &str) -> Self {
        let h = helper.trim().trim_start_matches('!');
        let first = h.split_whitespace().next().unwrap_or_default();
        let name = first.rsplit(['/', '\\']).next().unwrap_or(first);
        let name = name.strip_prefix("git-credential-").unwrap_or(name);
        match name.trim_end_matches(".exe") {
            "" => Keeper::Nobody,
            "store" => Keeper::PlainFile,
            "cache" => Keeper::Memory,
            _ => Keeper::Helper,
        }
    }
}

/// Why a login was not saved. None of these can hold the password.
#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error("a name is needed")]
    NoName,
    #[error("a password or token is needed")]
    NoSecret,
    #[error("a name or password cannot hold a line break")]
    BadText,
    #[error("the remote's address already names the user {0}")]
    AddressNames(String),
    #[error("git has no credential helper here, so it cannot keep a password")]
    Nobody,
    #[error("git did not keep the password")]
    NotKept,
    #[error("the server refused that name and password")]
    Refused,
    #[error(transparent)]
    Git(#[from] GitError),
}

/// Who would keep a login for `target`, as git's own config matching sees it.
pub async fn keeper(git: &Runner, target: &Target) -> Keeper {
    let args = ["config", "--get-urlmatch", "credential.helper", &target.url];
    let out = git
        .run_accepting_with_input_async(args, Mode::Background, None, &[0, 1])
        .await
        .unwrap_or_default();
    Keeper::of(&String::from_utf8_lossy(&out))
}

/// Hands the login to git, makes sure git kept it, then tries it on the server. One the server
/// refuses is forgotten again at once.
pub async fn save(
    git: &Runner,
    target: &Target,
    user: &str,
    secret: Secret,
) -> Result<(), LoginError> {
    let user = user.trim();
    let breaks = |t: &str| t.contains(['\n', '\r', '\0']);
    if user.is_empty() {
        return Err(LoginError::NoName);
    }
    if secret.is_empty() {
        return Err(LoginError::NoSecret);
    }
    if breaks(user) || breaks(secret.expose()) {
        return Err(LoginError::BadText);
    }
    if let Some(named) = target.user.as_ref().filter(|u| *u != user) {
        return Err(LoginError::AddressNames(named.clone()));
    }
    if keeper(git, target).await == Keeper::Nobody {
        return Err(LoginError::Nobody);
    }
    let quiet = git.never_asking();
    let input = target.describe(Some(user), Some(&secret));
    let approved = quiet.credential(Credential::Approve, &input).await;
    wipe(input);
    approved?;
    if git.dry_run {
        return Ok(());
    }
    // `approve` says nothing when a helper drops what it is given (gh's own helper does).
    let kept = quiet
        .credential(Credential::Fill, &target.describe(Some(user), None))
        .await
        .unwrap_or_default();
    let same = std::str::from_utf8(&kept).is_ok_and(|t| {
        t.lines()
            .any(|l| l.strip_prefix("password=") == Some(secret.expose()))
    });
    wipe(kept);
    drop(secret);
    if !same {
        return Err(LoginError::NotKept);
    }
    match check(&quiet, target, user).await {
        Err(GitError::Failed { stderr, .. }) if classify(&stderr) == Some(Problem::SignIn) => {
            forget(git, target, user).await?;
            Err(LoginError::Refused)
        }
        // Offline or a missing repository says nothing about the login.
        _ => Ok(()),
    }
}

/// Lists the remote's branches as `user`, never asking for anything.
async fn check(quiet: &Runner, target: &Target, user: &str) -> Result<(), GitError> {
    let name = format!("credential.{}.username={user}", target.url);
    let args = ["-c", &name, "ls-remote", "--heads", "--", &target.remote];
    quiet.run_async(args, Mode::Background).await.map(|_| ())
}

/// Has git forget the login kept for `user`.
pub async fn forget(git: &Runner, target: &Target, user: &str) -> Result<(), GitError> {
    git.never_asking()
        .credential(Credential::Reject, &target.describe(Some(user), None))
        .await
        .map(|_| ())
}

impl Repo {
    /// The HTTPS remote a push of the current branch goes to; `None` for SSH, plain HTTP and
    /// folder remotes.
    pub async fn login_target(&self) -> Option<Target> {
        let line = |out: Vec<u8>| String::from_utf8_lossy(&out).trim().to_string();
        let read = async |args: Vec<String>| {
            self.git
                .run_accepting_with_input_async(args, Mode::Background, None, &[0, 1])
                .await
                .map(line)
                .unwrap_or_default()
        };
        let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let branch = read(words(&["symbolic-ref", "--quiet", "--short", "HEAD"])).await;
        let key = format!("branch.{branch}.remote");
        let mut remote = read(words(&["config", "--get", &key])).await;
        if remote.is_empty() || remote == "." {
            remote = self.default_remote().await.ok()?;
        }
        // git's own answer, with its address rewrites applied.
        let args = words(&["remote", "get-url", "--push", "--", &remote]);
        let address = self.git.run_async(args, Mode::Background).await.ok()?;
        Target::new(&remote, &line(address))
    }

    /// As [`save`], and makes this repository use that login where several are kept for one host.
    pub async fn save_login(
        &self,
        target: &Target,
        user: &str,
        secret: Secret,
    ) -> Result<(), LoginError> {
        save(&self.git, target, user, secret).await?;
        if target.user.is_none() {
            let key = super::credentials::username_key(&target.url);
            self.set_local(&key, Some(user.trim())).await?;
        }
        Ok(())
    }

    /// The name this repository signs in to `target` with, when one is chosen.
    pub async fn login_name(&self, target: &Target) -> Option<String> {
        if target.user.is_some() {
            return target.user.clone();
        }
        let key = super::credentials::username_key(&target.url);
        let out = self
            .git
            .run_async(["config", "--get", "--", &key], Mode::Background)
            .await
            .ok()?;
        let name = String::from_utf8_lossy(&out).trim().to_string();
        (!name.is_empty()).then_some(name)
    }
}

#[cfg(test)]
#[path = "saved_login/tests.rs"]
mod tests;
