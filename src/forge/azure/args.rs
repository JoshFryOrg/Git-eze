//! Argument vectors for `az` (the Azure CLI with its `azure-devops` extension), pure and tested.
//! Every read asks for `--output json`; text a user typed (a title, a description, a comment)
//! reaches Azure DevOps inside a JSON file sent with `az devops invoke --in-file`, never as an
//! argument (`az repos pr create --description` takes the text itself, so it is not used).
//!
//! Checked against Microsoft's `az repos pr`, `az pipelines runs`, `az boards query` and
//! `az devops invoke` references (2026-12-16): `pr list` takes `--status`, `--top`,
//! `--repository`, `--project`, `--org`; `pr show`, `pr update`, `pr set-vote` (`approve`,
//! `wait-for-author`, ...), `pr checkout` and `pr policy list` take `--id`; `pr update` takes
//! `--status completed`, `--squash`, `--delete-source-branch` and `--draft`.

use std::path::Path;

use crate::forge::types::MergeMethod;

/// How many open pull requests, runs and work items are listed.
pub const LIST_LIMIT: &str = "100";
/// The REST API version `az devops invoke` asks for.
pub const API_VERSION: &str = "7.1";

/// One Azure DevOps repository: its organisation's URL, project and repository names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AzRepo {
    pub org_url: String,
    pub project: String,
    pub repo: String,
}

impl AzRepo {
    /// From a remote's host and the `org/project/repo` path `forge::detect` keeps.
    pub fn new(host: Option<&str>, path: &str) -> Option<AzRepo> {
        let mut parts = path.split('/').filter(|p| !p.is_empty());
        let (org, project, repo) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        Some(AzRepo {
            org_url: org_url(host.unwrap_or(super::DEFAULT_HOST), org),
            project: project.to_string(),
            repo: repo.to_string(),
        })
    }

    /// The pull request's page.
    pub fn pr_web_url(&self, id: u64) -> String {
        format!(
            "{}/{}/_git/{}/pullrequest/{id}",
            self.org_url, self.project, self.repo
        )
    }

    /// A pipeline run's page.
    pub fn build_web_url(&self, id: u64) -> String {
        format!(
            "{}/{}/_build/results?buildId={id}",
            self.org_url, self.project
        )
    }

    /// A work item's page (also where an `AB#123` link goes).
    pub fn work_item_url(&self, id: u64) -> String {
        format!("{}/{}/_workitems/edit/{id}", self.org_url, self.project)
    }
}

/// The organisation's URL: `https://dev.azure.com/<org>` for the service (and its SSH host),
/// `https://<org>.visualstudio.com` for the old addresses, `https://<host>/<collection>` for a
/// self-hosted Azure DevOps Server.
pub fn org_url(host: &str, org: &str) -> String {
    let host = host.to_ascii_lowercase();
    if host == "dev.azure.com" || host == "ssh.dev.azure.com" || host == "vs-ssh.visualstudio.com" {
        format!("https://dev.azure.com/{org}")
    } else if host.ends_with(".visualstudio.com") {
        format!("https://{host}")
    } else {
        format!("https://{host}/{org}")
    }
}

/// The `org/project/repo` path of a remote, from its host and URL path, in each form Azure
/// DevOps gives out: `org/project/_git/repo` (HTTPS), `v3/org/project/repo` (SSH),
/// `project/_git/repo` or `DefaultCollection/project/_git/repo` on `<org>.visualstudio.com`.
pub fn repo_path(host: &str, path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let host = host.to_ascii_lowercase();
    let triple = match parts.as_slice() {
        ["v3", org, project, repo] => [*org, *project, *repo],
        [org, project, "_git", repo] if !host.ends_with(".visualstudio.com") => {
            [*org, *project, *repo]
        }
        ["DefaultCollection", project, "_git", repo] | [project, "_git", repo] => {
            let org = host.strip_suffix(".visualstudio.com")?;
            [org, *project, *repo]
        }
        _ => return None,
    };
    Some(triple.join("/"))
}

fn v(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|s| s.to_string()).collect()
}

fn json_out(mut a: Vec<String>) -> Vec<String> {
    a.extend(v(&["--detect", "false", "--output", "json"]));
    a
}

fn with_org(mut a: Vec<String>, r: &AzRepo) -> Vec<String> {
    a.extend(["--org".to_string(), r.org_url.clone()]);
    json_out(a)
}

fn with_project(mut a: Vec<String>, r: &AzRepo) -> Vec<String> {
    a.extend(["--project".to_string(), r.project.clone()]);
    with_org(a, r)
}

pub fn pr_list(r: &AzRepo) -> Vec<String> {
    let a = v(&[
        "repos",
        "pr",
        "list",
        "--repository",
        &r.repo,
        "--status",
        "active",
        "--top",
        LIST_LIMIT,
    ]);
    with_project(a, r)
}

pub fn pr_show(r: &AzRepo, id: u64) -> Vec<String> {
    with_org(v(&["repos", "pr", "show", "--id", &id.to_string()]), r)
}

/// The policy evaluations of a pull request (its builds and other checks).
pub fn pr_policies(r: &AzRepo, id: u64) -> Vec<String> {
    with_org(
        v(&["repos", "pr", "policy", "list", "--id", &id.to_string()]),
        r,
    )
}

/// `az devops invoke` on one REST resource; `route` is `key=value` pairs.
fn invoke(r: &AzRepo, area: &str, resource: &str, route: &[String]) -> Vec<String> {
    let mut a = v(&["devops", "invoke", "--area", area, "--resource", resource]);
    if !route.is_empty() {
        a.push("--route-parameters".into());
        a.extend(route.iter().cloned());
    }
    a.extend(v(&["--api-version", API_VERSION]));
    with_org(a, r)
}

fn route(r: &AzRepo, extra: &[(&str, String)]) -> Vec<String> {
    let mut out = vec![
        format!("project={}", r.project),
        format!("repositoryId={}", r.repo),
    ];
    out.extend(extra.iter().map(|(k, val)| format!("{k}={val}")));
    out
}

pub fn pr_commits(r: &AzRepo, id: u64) -> Vec<String> {
    invoke(
        r,
        "git",
        "pullRequestCommits",
        &route(r, &[("pullRequestId", id.to_string())]),
    )
}

/// Pipeline runs for `branch`, newest first.
pub fn runs_list(r: &AzRepo, branch: &str) -> Vec<String> {
    let full = if branch.starts_with("refs/") {
        branch.to_string()
    } else {
        format!("refs/heads/{branch}")
    };
    let a = v(&[
        "pipelines",
        "runs",
        "list",
        "--branch",
        &full,
        "--top",
        LIST_LIMIT,
    ]);
    with_project(a, r)
}

/// The query for open work items of the project, newest change first. Fixed text, no user input.
pub const OPEN_WORK_ITEMS: &str = "SELECT [System.Id], [System.Title], [System.CreatedBy], \
     [System.Tags], [System.ChangedDate], [System.WorkItemType] FROM WorkItems \
     WHERE [System.TeamProject] = @project AND [System.State] NOT IN ('Closed', 'Done', 'Removed') \
     ORDER BY [System.ChangedDate] DESC";

pub fn work_items(r: &AzRepo) -> Vec<String> {
    with_project(v(&["boards", "query", "--wiql", OPEN_WORK_ITEMS]), r)
}

pub fn repo_show(r: &AzRepo) -> Vec<String> {
    with_project(v(&["repos", "show", "--repository", &r.repo]), r)
}

/// Who is signed in to the organisation (`_apis/connectionData`).
pub fn connection_data(org_url: &str) -> Vec<String> {
    json_out(v(&[
        "devops",
        "invoke",
        "--area",
        "Location",
        "--resource",
        "connectionData",
        "--org",
        org_url,
    ]))
}

/// Opens a pull request from the JSON body in `body_file` (title, description and branches).
pub fn pr_create(r: &AzRepo, body_file: &Path) -> Vec<String> {
    let mut a = invoke(r, "git", "pullRequests", &route(r, &[]));
    a.extend(v(&["--http-method", "POST", "--in-file"]));
    a.push(body_file.to_string_lossy().into_owned());
    a
}

/// Adds a comment thread from the JSON body in `body_file`.
pub fn pr_thread(r: &AzRepo, id: u64, body_file: &Path) -> Vec<String> {
    let mut a = invoke(
        r,
        "git",
        "pullRequestThreads",
        &route(r, &[("pullRequestId", id.to_string())]),
    );
    a.extend(v(&["--http-method", "POST", "--in-file"]));
    a.push(body_file.to_string_lossy().into_owned());
    a
}

/// Every comment thread of a pull request (N3a).
pub fn pr_threads(r: &AzRepo, id: u64) -> Vec<String> {
    invoke(
        r,
        "git",
        "pullRequestThreads",
        &route(r, &[("pullRequestId", id.to_string())]),
    )
}

/// Adds a comment to thread `thread` from the JSON body in `body_file`.
pub fn pr_thread_reply(r: &AzRepo, id: u64, thread: &str, body_file: &Path) -> Vec<String> {
    let mut a = invoke(
        r,
        "git",
        "pullRequestThreadComments",
        &route(
            r,
            &[
                ("pullRequestId", id.to_string()),
                ("threadId", thread.to_string()),
            ],
        ),
    );
    a.extend(v(&["--http-method", "POST", "--in-file"]));
    a.push(body_file.to_string_lossy().into_owned());
    a
}

/// Asks reviewers (users or groups, by name or email) on a pull request.
pub fn pr_reviewers_add(r: &AzRepo, id: u64, reviewers: &[String]) -> Vec<String> {
    let mut a = v(&[
        "repos",
        "pr",
        "reviewer",
        "add",
        "--id",
        &id.to_string(),
        "--reviewers",
    ]);
    a.extend(reviewers.iter().cloned());
    with_org(a, r)
}

pub fn pr_checkout(id: u64) -> Vec<String> {
    v(&["repos", "pr", "checkout", "--id", &id.to_string()])
}

/// Completes (merges) a pull request; Azure DevOps merges or squashes from here (a rebase is
/// refused before this is built).
pub fn pr_complete(r: &AzRepo, id: u64, method: MergeMethod, delete_branch: bool) -> Vec<String> {
    let b = |x: bool| if x { "true" } else { "false" };
    let a = v(&[
        "repos",
        "pr",
        "update",
        "--id",
        &id.to_string(),
        "--status",
        "completed",
        "--squash",
        b(method == MergeMethod::Squash),
        "--delete-source-branch",
        b(delete_branch),
    ]);
    with_org(a, r)
}

pub fn pr_draft(r: &AzRepo, id: u64, draft: bool) -> Vec<String> {
    let a = v(&[
        "repos",
        "pr",
        "update",
        "--id",
        &id.to_string(),
        "--draft",
        if draft { "true" } else { "false" },
    ]);
    with_org(a, r)
}

/// A vote: `approve` or `wait-for-author` (Azure DevOps' "request changes").
pub fn pr_vote(r: &AzRepo, id: u64, vote: &str) -> Vec<String> {
    with_org(
        v(&[
            "repos",
            "pr",
            "set-vote",
            "--id",
            &id.to_string(),
            "--vote",
            vote,
        ]),
        r,
    )
}

/// `az devops login` reading the personal access token from standard input.
pub fn paste_login(org_url: &str) -> Vec<String> {
    v(&["devops", "login", "--organization", org_url])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r() -> AzRepo {
        AzRepo::new(Some("dev.azure.com"), "contoso/Web/app").unwrap()
    }

    #[test]
    fn remote_paths_in_every_form() {
        assert_eq!(
            repo_path("dev.azure.com", "contoso/Web/_git/app").as_deref(),
            Some("contoso/Web/app")
        );
        assert_eq!(
            repo_path("ssh.dev.azure.com", "v3/contoso/Web/app").as_deref(),
            Some("contoso/Web/app")
        );
        assert_eq!(
            repo_path("contoso.visualstudio.com", "Web/_git/app").as_deref(),
            Some("contoso/Web/app")
        );
        assert_eq!(
            repo_path("contoso.visualstudio.com", "DefaultCollection/Web/_git/app").as_deref(),
            Some("contoso/Web/app")
        );
        assert_eq!(repo_path("dev.azure.com", "contoso/Web"), None);
        assert_eq!(
            org_url("ssh.dev.azure.com", "contoso"),
            "https://dev.azure.com/contoso"
        );
        assert_eq!(
            org_url("contoso.visualstudio.com", "contoso"),
            "https://contoso.visualstudio.com"
        );
        assert_eq!(
            org_url("tfs.corp.example", "Coll"),
            "https://tfs.corp.example/Coll"
        );
        assert_eq!(
            r().pr_web_url(7),
            "https://dev.azure.com/contoso/Web/_git/app/pullrequest/7"
        );
        assert_eq!(
            r().work_item_url(42),
            "https://dev.azure.com/contoso/Web/_workitems/edit/42"
        );
    }

    #[test]
    fn reads_ask_for_json_and_name_the_org() {
        for a in [
            pr_list(&r()),
            pr_show(&r(), 1),
            pr_policies(&r(), 1),
            pr_commits(&r(), 1),
            runs_list(&r(), "main"),
            work_items(&r()),
            repo_show(&r()),
        ] {
            assert!(
                a.ends_with(&["--output".to_string(), "json".to_string()]),
                "{a:?}"
            );
            assert!(
                a.contains(&"https://dev.azure.com/contoso".to_string()),
                "{a:?}"
            );
        }
        assert!(runs_list(&r(), "main").contains(&"refs/heads/main".to_string()));
    }

    #[test]
    fn actions_carry_no_user_text() {
        let f = Path::new("/tmp/body.json");
        let c = pr_create(&r(), f);
        assert!(c.contains(&"POST".to_string()) && c.last().unwrap().ends_with("body.json"));
        let t = pr_thread(&r(), 3, f);
        assert!(t.contains(&"pullRequestId=3".to_string()));
        let rv = pr_reviewers_add(&r(), 4, &["alice@example.com".into(), "Team A".into()]);
        assert_eq!(
            &rv[..9],
            &v(&[
                "repos",
                "pr",
                "reviewer",
                "add",
                "--id",
                "4",
                "--reviewers",
                "alice@example.com",
                "Team A"
            ])[..]
        );
        assert!(rv.windows(2).any(|w| w[0] == "--org"));
        let m = pr_complete(&r(), 4, MergeMethod::Squash, true);
        assert!(m.windows(2).any(|w| w == ["--squash", "true"]));
        assert!(m.windows(2).any(|w| w == ["--status", "completed"]));
        assert!(pr_vote(&r(), 4, "wait-for-author").contains(&"wait-for-author".to_string()));
        assert_eq!(pr_draft(&r(), 4, false)[6], "false");
    }
}
