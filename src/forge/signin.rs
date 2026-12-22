//! Signing in, per provider: what the sign-in dialog asks a backend, so the dialog never matches
//! on the provider itself. Which ways a backend offers is in its [`Capabilities`]
//! (`token_signin`, `browser_signin`); the token is handed to the provider's own CLI on standard
//! input and forgotten, never stored, logged or passed as an argument (`rulebook/forges.md`).

use std::path::Path;

use super::ForgeKind;
use crate::git::{CommandLog, GitError};

#[cfg(test)]
use super::Capabilities;

/// The page where a token with the right scopes is created, for `host` (the provider's own host
/// for a self-hosted server); `None` for a backend without token sign-in.
pub fn token_page_url(kind: ForgeKind, host: Option<&str>) -> Option<String> {
    match kind {
        ForgeKind::GitHub => Some(super::github::token_login::TOKEN_PAGE_URL.to_string()),
        ForgeKind::GitLab => Some(super::gitlab::token_page_url(
            host.unwrap_or(super::gitlab::DEFAULT_HOST),
        )),
        ForgeKind::AzureDevOps => Some(super::azure::token_page_url(
            host.unwrap_or("https://dev.azure.com"),
        )),
        ForgeKind::Bitbucket | ForgeKind::Gitea | ForgeKind::Plain => None,
    }
}

/// Where a token for git itself is made on `host`, for the hosts whose page is known; `path` is
/// the rest of the remote's address.
pub fn git_token_page(host: &str, path: &str) -> Option<String> {
    let kind = super::remote::known_host(host.split(':').next()?);
    match kind {
        ForgeKind::Bitbucket => {
            Some("https://id.atlassian.com/manage-profile/security/api-tokens".into())
        }
        ForgeKind::Gitea => Some(format!("https://{host}/user/settings/applications")),
        ForgeKind::AzureDevOps => {
            let org = path.split('/').next().filter(|o| !o.is_empty())?;
            token_page_url(kind, Some(&format!("https://{host}/{org}")))
        }
        kind => token_page_url(kind, Some(host)),
    }
}

/// The "host" the sign-in dialog passes for a remote: its host, or for Azure DevOps (whose
/// accounts are per organisation) the organisation's URL.
pub fn signin_host(r: &super::RemoteForge) -> Option<String> {
    match r.kind {
        ForgeKind::AzureDevOps => super::azure::org_url_of(r.host.as_deref(), &r.repo),
        _ => r.host.clone(),
    }
}

/// The CLI's short name, for messages ("gh").
pub fn cli_name(kind: ForgeKind) -> &'static str {
    match kind {
        ForgeKind::GitHub => "gh",
        ForgeKind::GitLab => "glab",
        ForgeKind::AzureDevOps => "az",
        ForgeKind::Gitea => "tea",
        ForgeKind::Bitbucket | ForgeKind::Plain => "git",
    }
}

/// Whether the backend's CLI starts: its version, read through `Runner`.
pub async fn cli_found(kind: ForgeKind, program: &Path, log: &CommandLog) -> bool {
    match kind {
        ForgeKind::GitHub => super::github::token_login::gh_version(program, log)
            .await
            .is_some(),
        ForgeKind::GitLab => super::gitlab::found(program, log).await,
        ForgeKind::AzureDevOps => super::azure::found(program, log).await,
        ForgeKind::Gitea => super::gitea::found(program, log).await,
        ForgeKind::Bitbucket | ForgeKind::Plain => false,
    }
}

/// Signs `program` in, in the account folder `folder`, with a pasted token (wiped after use).
pub async fn paste_login(
    kind: ForgeKind,
    program: &Path,
    log: &CommandLog,
    folder: &Path,
    host: Option<&str>,
    token: String,
) -> Result<(), GitError> {
    match kind {
        ForgeKind::GitHub => {
            super::github::token_login::paste_login(program, log, folder, token).await
        }
        ForgeKind::GitLab => super::gitlab::paste_login(program, log, folder, host, token).await,
        ForgeKind::AzureDevOps => match host {
            Some(org) => super::azure::paste_login(program, log, folder, org, token).await,
            None => {
                drop(token);
                Err(GitError::Other("no Azure DevOps organisation".into()))
            }
        },
        // tea takes a token only as an argument: sign in with `tea login add` in a terminal.
        ForgeKind::Gitea => {
            let _ = (program, log, folder, host);
            drop(token);
            Err(GitError::Other(
                "tea cannot take a token safely: run `tea login add` in a terminal".into(),
            ))
        }
        ForgeKind::Bitbucket => {
            drop(token);
            Err(GitError::Other(
                "Bitbucket uses the saved Git login for this repository".into(),
            ))
        }
        ForgeKind::Plain => {
            let _ = (program, log, folder, host);
            drop(token);
            Err(GitError::Other("plain git has no accounts".into()))
        }
    }
}

/// Who is signed in, in the account folder `folder`: the CLI asked in the background.
pub async fn signed_in_login(
    kind: ForgeKind,
    program: &Path,
    log: &CommandLog,
    folder: &Path,
    host: Option<&str>,
) -> Option<String> {
    match kind {
        ForgeKind::GitHub => super::github::token_login::check(program, log, Some(folder))
            .await
            .ok()?
            .first()
            .map(|s| s.login.clone()),
        ForgeKind::GitLab => super::gitlab::signed_in_login(program, log, Some(folder), host).await,
        ForgeKind::AzureDevOps => {
            super::azure::signed_in_login(program, log, Some(folder), host?).await
        }
        ForgeKind::Gitea => match super::gitea::availability_in(
            program,
            &std::env::temp_dir(),
            log.clone(),
            host,
            Some(folder),
        )
        .await
        {
            super::Availability::Ready { login } => Some(login),
            _ => None,
        },
        ForgeKind::Bitbucket | ForgeKind::Plain => {
            let _ = (program, log, folder, host);
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;

    #[test]
    fn only_backends_that_declare_token_sign_in_have_a_token_page() {
        for kind in ForgeKind::ALL {
            let caps: Capabilities = kind.capabilities();
            assert_eq!(
                token_page_url(kind, Some("example.org")).is_some(),
                caps.token_signin,
                "{kind:?}"
            );
        }
        let t = tempfile::tempdir().unwrap();
        assert!(
            paste_login(
                ForgeKind::Plain,
                &t.path().join("x"),
                &CommandLog::default(),
                t.path(),
                None,
                "secret".into()
            )
            .wait()
            .is_err()
        );
    }
}
