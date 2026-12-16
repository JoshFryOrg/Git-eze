//! Bitbucket Cloud REST, using git-owned credentials for one HTTPS exchange at a time.
//! No credentials, authorization headers or response bodies enter the command log.
mod model;
#[cfg(test)]
mod tests;

use super::*;
use crate::git::{CommandLog, GitError, Mode, Runner};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const API: &str = "https://api.bitbucket.org/2.0/";
const SIGNED_OUT: &str =
    "Bitbucket needs a saved git API token; choose the Git login for this repository in Accounts";

/// Injected HTTP boundary. Implementations must never log token or response contents.
pub trait Transport: Send + Sync {
    fn send(
        &self,
        method: &str,
        url: &str,
        token: &str,
        body: Option<&Value>,
    ) -> Result<Value, GitError>;
}

struct Http;
impl Transport for Http {
    fn send(
        &self,
        method: &str,
        url: &str,
        token: &str,
        body: Option<&Value>,
    ) -> Result<Value, GitError> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(std::time::Duration::from_secs(30)))
            .build()
            .into();
        let mut authorization = ureq::http::HeaderValue::from_str(&format!("Bearer {token}"))
            .map_err(|_| err("Bitbucket saved token is not valid for HTTP authentication"))?;
        authorization.set_sensitive(true);
        let request = ureq::http::Request::builder()
            .method(method)
            .uri(url)
            .header("Authorization", authorization)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .body(body.map(Value::to_string).unwrap_or_default())
            .map_err(|_| err("Bitbucket request could not be built"))?;
        let mut response = agent
            .run(request)
            .map_err(|_| err("Bitbucket could not be reached"))?;
        let status = response.status().as_u16();
        match status {
            401 => return Err(err(SIGNED_OUT)),
            403 => {
                return Err(err(
                    "Bitbucket refused this action; check the saved token's permissions",
                ));
            }
            429 => return Err(err("Bitbucket rate limit reached")),
            202 => {
                return Err(err(
                    "Bitbucket accepted the action for processing; refresh to check its result",
                ));
            }
            200..=299 => (),
            _ => return Err(err(&format!("Bitbucket request failed (HTTP {status})"))),
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_vec()
            .map_err(|_| err("Bitbucket response could not be read"))?;
        if bytes.is_empty() {
            return Ok(Value::Null);
        }
        // Never include a serde diagnostic: it can contain response data.
        serde_json::from_slice(&bytes).map_err(|_| err("Bitbucket returned an invalid response"))
    }
}

fn err(s: &str) -> GitError {
    GitError::Other(s.into())
}
fn unsupported(s: &str) -> GitError {
    err(&format!("Bitbucket does not support {s} from the app"))
}

/// A provider repository. Account selection is git's repo-local credential username setting.
pub struct Bitbucket {
    pub runner: Runner,
    repo: String,
    cloud: bool,
    transport: Arc<dyn Transport>,
}

impl Bitbucket {
    pub fn new(
        program: impl Into<PathBuf>,
        dir: &Path,
        log: CommandLog,
        repo: &str,
        host: Option<&str>,
    ) -> Self {
        let mut runner = Runner::new(program, dir, log);
        // Git's background mode disables terminal prompts; GCM also needs its own switch.
        runner.env.push(("GCM_INTERACTIVE".into(), "Never".into()));
        runner.env.push(("GIT_ASKPASS".into(), "".into()));
        runner.env.push(("SSH_ASKPASS".into(), "".into()));
        Self {
            runner,
            repo: repo.into(),
            cloud: host.is_none_or(|h| h == "bitbucket.org"),
            transport: Arc::new(Http),
        }
    }

    pub fn with_transport(mut self, transport: Arc<dyn Transport>) -> Self {
        self.transport = transport;
        self
    }

    fn repo_path(&self) -> Result<String, GitError> {
        let parts: Vec<_> = self.repo.split('/').collect();
        if !self.cloud
            || parts.len() != 2
            || parts
                .iter()
                .any(|s| s.is_empty() || *s == "." || *s == ".." || s.chars().any(char::is_control))
        {
            return Err(err(
                "Bitbucket Cloud needs a bitbucket.org workspace/repository remote",
            ));
        }
        Ok(format!(
            "repositories/{}/{}",
            encode(parts[0]),
            encode(parts[1])
        ))
    }

    fn request(&self, method: &str, url: &str, body: Option<&Value>) -> Result<Value, GitError> {
        // Validate server-supplied pagination URLs before even reading a credential.
        if !url.starts_with(API) || url.contains(['\r', '\n', '\\', '#']) {
            return Err(err("Bitbucket returned an unsafe API link"));
        }
        self.repo_path()?;
        if method != "GET" && self.runner.dry_run {
            self.runner.log.push(crate::git::runner::LogEntry {
                display: format!("Bitbucket {method} {url}"),
                exit_code: None,
                stderr: String::new(),
                duration: std::time::Duration::ZERO,
                background: false,
                dry_run: true,
                at: 0,
            });
            return Ok(Value::Null);
        }
        // git applies credential.<url>.username, useHttpPath and helper selection itself.
        // useHttpPath helpers distinguish URLs with and without .git. Preserve origin's path.
        let origin = self.runner.run_accepting(
            ["config", "--local", "--get", "remote.origin.url"],
            Mode::Background,
            None,
            &[0, 1],
        )?;
        let origin = std::str::from_utf8(&origin).unwrap_or_default().trim();
        let path = origin.split_once("://").and_then(|(scheme, rest)| {
            if !matches!(scheme, "https" | "http") {
                return None;
            }
            let (host, path) = rest.split_once('/')?;
            let host = host.rsplit('@').next()?;
            (host == "bitbucket.org" && path.trim_end_matches(".git") == self.repo).then_some(path)
        });
        let fallback = format!("{}.git", self.repo);
        let path = path.unwrap_or(&fallback);
        let input = format!("protocol=https\nhost=bitbucket.org\npath={path}\n\n");
        let mut output = self
            .runner
            .credential_fill(input.as_bytes())
            .map_err(|_| err(SIGNED_OUT))?;
        let started = std::time::Instant::now();
        let result = (|| {
            let text = std::str::from_utf8(&output).map_err(|_| err(SIGNED_OUT))?;
            let token = text
                .lines()
                .find_map(|s| s.strip_prefix("password="))
                .filter(|s| !s.is_empty())
                .ok_or_else(|| err(SIGNED_OUT))?;
            self.transport.send(method, url, token, body)
        })();
        output.fill(0);
        std::hint::black_box(&output);
        // Keep the operation visible without headers, bodies or server-supplied query data.
        self.runner.log.push(crate::git::runner::LogEntry {
            display: format!(
                "Bitbucket {method} {}",
                url.split('?').next().unwrap_or(url)
            ),
            exit_code: Some(if result.is_ok() { 0 } else { 1 }),
            stderr: String::new(),
            duration: started.elapsed(),
            background: method == "GET",
            dry_run: false,
            at: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0),
        });
        result
    }

    fn api(&self, method: &str, suffix: &str, body: Option<&Value>) -> Result<Value, GitError> {
        self.request(method, &format!("{API}{}{suffix}", self.repo_path()?), body)
    }

    fn pages(&self, suffix: &str) -> Result<Vec<Value>, GitError> {
        let mut url = format!("{API}{}{suffix}", self.repo_path()?);
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        loop {
            if !seen.insert(url.clone()) {
                return Err(err("Bitbucket repeated a page"));
            }
            let page = self.request("GET", &url, None)?;
            let values = page["values"]
                .as_array()
                .ok_or_else(|| err("Bitbucket returned an invalid page"))?;
            out.extend(values.iter().cloned());
            match page["next"].as_str().filter(|s| !s.is_empty()) {
                Some(next) => url = next.to_owned(),
                None => break,
            }
        }
        Ok(out)
    }

    pub fn availability(&self) -> Availability {
        match self.request("GET", &format!("{API}user"), None) {
            Ok(v) => Availability::Ready {
                login: model::login(&v),
            },
            Err(_) => Availability::SignedOut,
        }
    }
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub fn problem(e: &GitError) -> Problem {
    let s = e.to_string();
    if s.contains("rate limit") {
        Problem::RateLimited
    } else if s.contains("saved git API token") {
        Problem::SignedOut
    } else {
        Problem::Other(s)
    }
}

impl Forge for Bitbucket {
    fn kind(&self) -> ForgeKind {
        ForgeKind::Bitbucket
    }
    fn problem(&self, e: &GitError) -> Problem {
        problem(e)
    }
    fn change_requests(&self) -> Result<Vec<ChangeRequest>, GitError> {
        Ok(self
            .pages("/pullrequests?state=OPEN&pagelen=100")?
            .iter()
            .map(model::change)
            .collect())
    }
    fn change_request(&self, number: u64) -> Result<ChangeRequestDetail, GitError> {
        let v = self.api("GET", &format!("/pullrequests/{number}"), None)?;
        let mut detail = model::detail(&v);
        detail.commits = self
            .pages(&format!("/pullrequests/{number}/commits?pagelen=100"))?
            .iter()
            .map(model::commit)
            .collect();
        detail.files = self
            .pages(&format!("/pullrequests/{number}/diffstat?pagelen=100"))?
            .iter()
            .map(model::file)
            .collect();
        Ok(detail)
    }
    fn checks(&self, number: u64) -> Result<Vec<Check>, GitError> {
        Ok(self
            .pages(&format!("/pullrequests/{number}/statuses?pagelen=100"))?
            .iter()
            .map(model::check)
            .collect())
    }
    fn runs(&self, branch: &str, head: &str) -> Result<Vec<CheckRun>, GitError> {
        if head.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .pages(&format!("/commit/{}/statuses?pagelen=100", encode(head)))?
            .iter()
            .map(|v| {
                let c = model::check(v);
                CheckRun {
                    pipeline: c.name.clone(),
                    title: c.name,
                    state: c.state,
                    branch: branch.into(),
                    head_sha: head.into(),
                    url: c.link,
                    ..Default::default()
                }
            })
            .collect())
    }
    // Native issue tracking was removed from Bitbucket Cloud; no releases API either.
    fn issues(&self) -> Result<Vec<Issue>, GitError> {
        Ok(Vec::new())
    }
    fn releases(&self) -> Result<Vec<Release>, GitError> {
        Ok(Vec::new())
    }
    fn default_branch(&self) -> Result<String, GitError> {
        let v = self.api("GET", "", None)?;
        v["mainbranch"]["name"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| err("Bitbucket repository has no default branch"))
    }
    fn create_change_request(&self, new: &NewChangeRequest) -> Result<String, GitError> {
        if !new.labels.is_empty() {
            return Err(unsupported("pull request labels"));
        }
        let reviewers: Vec<_> = new.reviewers.iter().map(|s| json!({"uuid": s})).collect();
        let v = self.api(
            "POST",
            "/pullrequests",
            Some(&json!({"title": new.title, "description": new.body,
            "source": {"branch": {"name": new.head}}, "destination": {"branch": {"name": new.base}},
            "draft": new.draft, "reviewers": reviewers})),
        )?;
        if self.runner.dry_run {
            return Ok(String::new());
        }
        v["links"]["html"]["href"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| err("Bitbucket did not return a pull request URL"))
    }
    fn checkout(&self, number: u64) -> Result<(), GitError> {
        let v = self.api("GET", &format!("/pullrequests/{number}"), None)?;
        // Cloud has no documented pull-request refs. Fetch the source branch, including forks.
        let branch = model::text(&v["source"]["branch"], "name");
        if branch.is_empty() || branch.starts_with('-') {
            return Err(err("Bitbucket returned an invalid source branch"));
        }
        let source = v["source"]["repository"]["full_name"]
            .as_str()
            .ok_or_else(|| err("Bitbucket returned no source repository"))?;
        let parts: Vec<_> = source.split('/').collect();
        if parts.len() != 2
            || parts
                .iter()
                .any(|p| p.is_empty() || *p == "." || *p == "..")
        {
            return Err(err("Bitbucket returned an invalid source repository"));
        }
        let url = format!(
            "https://bitbucket.org/{}/{}.git",
            encode(parts[0]),
            encode(parts[1])
        );
        self.runner.run(
            ["fetch", "--", &url, &format!("refs/heads/{branch}")],
            Mode::User,
        )?;
        self.runner
            .run(["switch", "--detach", "FETCH_HEAD"], Mode::User)
            .map(|_| ())
    }
    fn merge(&self, number: u64, method: MergeMethod, delete: bool) -> Result<(), GitError> {
        let strategy = match method {
            MergeMethod::Merge => "merge_commit",
            MergeMethod::Squash => "squash",
            MergeMethod::Rebase => "rebase_merge",
        };
        self.api("POST", &format!("/pullrequests/{number}/merge"), Some(&json!({"type": "pullrequest", "merge_strategy": strategy, "close_source_branch": delete}))).map(|_| ())
    }
    fn set_draft(&self, number: u64, draft: bool) -> Result<(), GitError> {
        self.api(
            "PUT",
            &format!("/pullrequests/{number}"),
            Some(&json!({"draft": draft})),
        )
        .map(|_| ())
    }
    fn comment(&self, number: u64, body: &str) -> Result<(), GitError> {
        self.api(
            "POST",
            &format!("/pullrequests/{number}/comments"),
            Some(&json!({"content": {"raw": body}})),
        )
        .map(|_| ())
    }
    fn review(&self, number: u64, kind: ReviewKind, body: &str) -> Result<(), GitError> {
        if !body.is_empty() {
            self.comment(number, body)?;
        }
        let action = match kind {
            ReviewKind::Approve => "approve",
            ReviewKind::RequestChanges => "request-changes",
        };
        self.api(
            "POST",
            &format!("/pullrequests/{number}/{action}"),
            Some(&json!({})),
        )
        .map(|_| ())
    }
    fn rerun_failed(&self, _: u64) -> Result<(), GitError> {
        Err(unsupported("re-running commit statuses"))
    }
}
