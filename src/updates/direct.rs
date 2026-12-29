//! Git-eze's own releases without `gh`: the public GitHub API and release downloads over HTTPS,
//! for when gh is missing or signed out ([`source`]). No credential is sent. Only the hosts in
//! [`API_HOSTS`] and [`FILE_HOSTS`] are ever asked: redirects are followed here, one at a time,
//! never by the HTTP library. The same version choice, checksum and confirmation as through gh.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::release::{self, Release};
use super::{GhState, UpdateError, io_err};
use crate::git::{CommandLog, Mode, Runner};

const API: &str = "https://api.github.com";
const SITE: &str = "https://github.com";
const API_HOSTS: &[&str] = &["api.github.com"];
/// Where a release download starts, and where GitHub sends it on to (checked 2026-12-22: the
/// second since April 2025, the third before it).
const FILE_HOSTS: &[&str] = &[
    "github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];
const MAX_REDIRECTS: usize = 4;
/// A release's description and file list.
const MAX_JSON: u64 = 4 * 1024 * 1024;
/// Several times the largest package published so far.
const MAX_FILE: u64 = 400 * 1024 * 1024;
/// What a request says it is; nothing about the user or their computer.
const AGENT: &str = "git-eze";

/// GitHub over HTTPS, signed in to nothing.
#[derive(Clone, Debug)]
pub struct Direct {
    api: String,
    site: String,
    api_hosts: Vec<String>,
    file_hosts: Vec<String>,
    https_only: bool,
    max_file: u64,
}

impl Direct {
    /// The real service; in the crate's own tests, an address nobody answers.
    pub fn github() -> Self {
        #[cfg(test)]
        return Self::at("http://127.0.0.1:1", &["127.0.0.1:1"]);
        #[cfg(not(test))]
        Self::new(API, SITE, API_HOSTS, FILE_HOSTS)
    }

    fn new(api: &str, site: &str, api_hosts: &[&str], file_hosts: &[&str]) -> Self {
        let own = |h: &[&str]| h.iter().map(|h| h.to_string()).collect();
        Self {
            api: api.into(),
            site: site.into(),
            api_hosts: own(api_hosts),
            file_hosts: own(file_hosts),
            https_only: true,
            max_file: MAX_FILE,
        }
    }

    #[cfg(test)]
    pub fn at(url: &str, hosts: &[&str]) -> Self {
        Self {
            https_only: false,
            ..Self::new(url, url, hosts, hosts)
        }
    }

    /// Asks for `url`, following redirects to `hosts` only.
    fn get(&self, url: String, hosts: &[String]) -> Result<Answer, UpdateError> {
        // The system's proxy, except for the tests' own server on this computer.
        let proxy = ureq::Proxy::try_from_env().filter(|_| self.https_only);
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .proxy(proxy)
            .https_only(self.https_only)
            .max_redirects(0)
            .http_status_as_error(false)
            .user_agent(AGENT)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_secs(30 * 60)))
            .build()
            .into();
        let mut url = url;
        for _ in 0..=MAX_REDIRECTS {
            if !self.allowed(&url, hosts) {
                return Err(UpdateError::OtherHost);
            }
            let answer = agent
                .get(&url)
                .header("Accept", "application/vnd.github+json, */*")
                .call()
                .map_err(http_err)?;
            let status = answer.status().as_u16();
            let header = |n: &str| answer.headers().get(n).and_then(|v| v.to_str().ok());
            match status {
                200 => return Ok(answer),
                301 | 302 | 303 | 307 | 308 => {
                    url = header("location")
                        .ok_or(UpdateError::OtherHost)?
                        .to_string();
                }
                404 => return Err(UpdateError::NoRelease),
                403 | 429 => {
                    let spent = header("x-ratelimit-remaining") == Some("0");
                    if spent || status == 429 || header("retry-after").is_some() {
                        let reset = header("x-ratelimit-reset").and_then(|r| r.parse().ok());
                        return Err(UpdateError::RateLimited(minutes_until(
                            reset,
                            super::now_secs(),
                        )));
                    }
                    return Err(UpdateError::Failed(format!("GitHub answered {status}")));
                }
                _ => return Err(UpdateError::Failed(format!("GitHub answered {status}"))),
            }
        }
        Err(UpdateError::OtherHost)
    }

    /// Whether `url` is HTTPS on one of `hosts`, with no name or password in it.
    fn allowed(&self, url: &str, hosts: &[String]) -> bool {
        let Ok(uri) = url.parse::<ureq::http::Uri>() else {
            return false;
        };
        let scheme = uri.scheme_str() == Some("https") || !self.https_only;
        // The whole authority: a port or a user name makes it another place.
        let host = uri.authority().map(|a| a.as_str().to_ascii_lowercase());
        scheme && host.is_some_and(|h| hosts.contains(&h))
    }

    fn latest(&self, repo: &str) -> Result<Option<Release>, UpdateError> {
        let url = format!("{}/repos/{repo}/releases/latest", self.api);
        let mut answer = match self.get(url, &self.api_hosts) {
            Err(UpdateError::NoRelease) => return Ok(None),
            other => other?,
        };
        let body = answer
            .body_mut()
            .with_config()
            .limit(MAX_JSON)
            .read_to_vec()
            .map_err(http_err)?;
        release::parse_release(&body)
            .map(Some)
            .map_err(UpdateError::from)
    }

    /// The descriptions of `repo`'s newest releases.
    pub(super) fn notes(&self, repo: &str) -> Result<Vec<super::notes::Note>, UpdateError> {
        let url = format!("{}/repos/{repo}/releases?per_page=30", self.api);
        let mut answer = self.get(url, &self.api_hosts)?;
        let body = answer
            .body_mut()
            .with_config()
            .limit(MAX_JSON)
            .read_to_vec()
            .map_err(http_err)?;
        super::notes::parse_list(&body)
    }

    /// One file of a release into `dir`; what was written is removed when it fails.
    fn download(&self, repo: &str, tag: &str, asset: &str, dir: &Path) -> Result<(), UpdateError> {
        if ![tag, asset].iter().all(|w| plain_name(w)) {
            return Err(UpdateError::OtherHost);
        }
        let url = format!("{}/{repo}/releases/download/{tag}/{asset}", self.site);
        let mut answer = self.get(url, &self.file_hosts)?;
        if answer.body().content_length().unwrap_or(0) > self.max_file {
            return Err(UpdateError::TooLarge);
        }
        let to = dir.join(asset);
        let written = self.write_body(&mut answer, &to);
        if written.is_err() {
            let _ = std::fs::remove_file(&to);
        }
        written
    }

    fn write_body(&self, answer: &mut Answer, to: &Path) -> Result<(), UpdateError> {
        let mut file = std::fs::File::create(to).map_err(io_err)?;
        let mut body = answer
            .body_mut()
            .with_config()
            .limit(u64::MAX)
            .reader()
            .take(self.max_file + 1);
        let mut buf = vec![0u8; 64 * 1024];
        let mut total = 0;
        loop {
            // A read fails on the network, a write on the disk: told apart for the message.
            let n = body.read(&mut buf).map_err(|_| UpdateError::Offline)?;
            if n == 0 {
                return file.flush().map_err(io_err);
            }
            total += n as u64;
            if total > self.max_file {
                return Err(UpdateError::TooLarge);
            }
            file.write_all(&buf[..n]).map_err(io_err)?;
        }
    }
}

type Answer = ureq::http::Response<ureq::Body>;

/// A tag or file name that can stand in an address as it is.
fn plain_name(w: &str) -> bool {
    let ok = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'+');
    !w.is_empty() && !w.starts_with('.') && w.bytes().all(ok)
}

/// Whole minutes until `reset` (seconds since 1970), at least one.
fn minutes_until(reset: Option<u64>, now: u64) -> Option<u64> {
    reset.map(|r| r.saturating_sub(now).div_ceil(60).clamp(1, 60))
}

fn http_err(e: ureq::Error) -> UpdateError {
    match e {
        ureq::Error::BodyExceedsLimit(_) => UpdateError::TooLarge,
        ureq::Error::Io(_)
        | ureq::Error::Timeout(_)
        | ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed => UpdateError::Offline,
        e => UpdateError::Failed(e.to_string()),
    }
}

/// Where the app's own releases are read from.
#[derive(Clone)]
pub enum Source {
    Gh(Runner),
    Direct(Direct, CommandLog),
}

impl Source {
    pub fn log(&self) -> &CommandLog {
        match self {
            Source::Gh(r) => &r.log,
            Source::Direct(_, log) => log,
        }
    }

    /// The app's latest release and the repository it was found in.
    pub async fn latest_app_release(&self) -> Result<Option<(&'static str, Release)>, UpdateError> {
        let direct = match self {
            Source::Gh(gh) => return super::latest_app_release(gh).await,
            Source::Direct(d, _) => d,
        };
        for repo in release::APP_REPOS {
            let d = direct.clone();
            if let Some(r) = crate::offload::unblock(move || d.latest(repo)).await? {
                return Ok(Some((repo, r)));
            }
        }
        Ok(None)
    }

    /// Downloads one file of a release into `dir`.
    pub(super) async fn download(
        &self,
        repo: &str,
        tag: &str,
        asset: &str,
        dir: &Path,
    ) -> Result<(), UpdateError> {
        match self {
            Source::Gh(gh) => {
                gh.run_async(release::download(repo, tag, asset, dir), Mode::User)
                    .await?;
                Ok(())
            }
            Source::Direct(d, _) => {
                let (d, dir) = (d.clone(), dir.to_path_buf());
                let words = [repo, tag, asset].map(str::to_string);
                crate::offload::unblock(move || d.download(&words[0], &words[1], &words[2], &dir))
                    .await
            }
        }
    }
}

/// gh when it is there and signed in (the user's own, else an account added in the app); GitHub
/// directly otherwise.
pub async fn source(gh: &Path, log: &CommandLog, data_dir: Option<PathBuf>) -> Source {
    let account = super::account_dir(gh, log, data_dir.as_deref()).await;
    match super::gh_state_in(gh, log, account.as_deref()).await {
        GhState::Ready => Source::Gh(super::gh_runner_in(
            gh,
            &std::env::temp_dir(),
            log,
            account.as_deref(),
        )),
        _ => Source::Direct(Direct::github(), log.clone()),
    }
}

#[cfg(test)]
#[path = "direct_tests.rs"]
mod tests;
