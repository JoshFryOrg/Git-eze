//! Which forge a remote is on, from its URL alone (pure). A remote with no known provider (a bare
//! SSH or HTTPS git server, a `file://` URL, a folder path) is plain git: [`ForgeKind::Plain`].

use std::collections::BTreeMap;

use super::ForgeKind;

/// One remote's forge and the repository's path there (`owner/name`, or a deeper group path).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RemoteForge {
    pub kind: ForgeKind,
    /// The host (`github.com`); `None` for a local remote or no remote.
    pub host: Option<String>,
    /// The path on the host without `.git`; empty for plain git.
    pub repo: String,
}

/// The host and path of a network URL (`https://`, `http://`, `ssh://`, `git://`, or scp-like
/// `user@host:path`); `None` for `file://` and folder paths.
pub fn host_and_path(url: &str) -> Option<(String, String)> {
    let url = url.trim();
    let (host, path) = if let Some((scheme, rest)) = url.split_once("://") {
        if !matches!(
            scheme,
            "https" | "http" | "ssh" | "git" | "git+ssh" | "ssh+git"
        ) {
            return None;
        }
        let (auth_host, path) = rest.split_once('/')?;
        (auth_host.to_string(), path.to_string())
    } else {
        // scp-like `[user@]host:path`, but not a Windows drive (`C:\x`, `C:/x`) or a path.
        let (h, p) = url.split_once(':')?;
        if h.len() <= 1 || h.contains('/') || h.contains('\\') || p.starts_with("//") {
            return None;
        }
        (h.to_string(), p.to_string())
    };
    let host = host.rsplit('@').next()?; // drop `user@` / `user:pass@`
    let host = host.split(':').next()?.to_ascii_lowercase(); // drop `:port`
    let path = path
        .trim_matches('/')
        .trim_end_matches(".git")
        .trim_matches('/')
        .to_string();
    (!host.is_empty()).then_some((host, path))
}

/// The backend a host uses by itself, before any override.
pub fn known_host(host: &str) -> ForgeKind {
    match host {
        "github.com" | "www.github.com" => ForgeKind::GitHub,
        "gitlab.com" | "www.gitlab.com" => ForgeKind::GitLab,
        "dev.azure.com" | "ssh.dev.azure.com" | "vs-ssh.visualstudio.com" => ForgeKind::AzureDevOps,
        h if h.ends_with(".visualstudio.com") => ForgeKind::AzureDevOps,
        "bitbucket.org" => ForgeKind::Bitbucket,
        "gitea.com" | "codeberg.org" => ForgeKind::Gitea,
        _ => ForgeKind::Plain,
    }
}

/// The forge for `url`: a per-host override from settings wins, then the known hosts, else plain
/// git. A backend that needs `owner/name` and gets fewer parts falls back to plain git.
pub fn detect(url: &str, overrides: &BTreeMap<String, ForgeKind>) -> RemoteForge {
    let Some((host, path)) = host_and_path(url) else {
        return RemoteForge::default_plain();
    };
    let kind = overrides
        .get(&host)
        .copied()
        .unwrap_or_else(|| known_host(&host));
    // Azure DevOps paths come in several shapes; keep `org/project/repo`.
    let path = match kind {
        ForgeKind::AzureDevOps => super::azure::args::repo_path(&host, &path).unwrap_or_default(),
        _ => path,
    };
    let parts = path.split('/').filter(|p| !p.is_empty()).count();
    let ok = match kind {
        ForgeKind::Plain => true,
        ForgeKind::GitHub => parts == 2,
        // GitLab allows nested groups: `group/sub/project`.
        ForgeKind::GitLab => parts >= 2,
        ForgeKind::AzureDevOps => parts == 3,
        ForgeKind::Gitea => parts == 2,
        ForgeKind::Bitbucket => host == "bitbucket.org" && parts == 2,
    };
    if !ok || kind == ForgeKind::Plain {
        return RemoteForge {
            kind: ForgeKind::Plain,
            host: Some(host),
            repo: String::new(),
        };
    }
    RemoteForge {
        kind,
        host: Some(host),
        repo: path,
    }
}

/// Reads the Settings field "Provider per host": `host=backend` pairs separated by commas, spaces
/// or new lines (`ghe.corp.example=github, git.corp.example=plain`). Returns the overrides and
/// the parts that could not be read, so the UI can say which.
pub fn parse_host_overrides(text: &str) -> (BTreeMap<String, ForgeKind>, Vec<String>) {
    let mut out = BTreeMap::new();
    let mut bad = Vec::new();
    for part in text
        .split([',', ' ', '\n', ';'])
        .filter(|p| !p.trim().is_empty())
    {
        let part = part.trim();
        match part.split_once('=') {
            Some((h, k)) if !h.trim().is_empty() => match ForgeKind::from_key(k.trim()) {
                Some(kind) => {
                    out.insert(h.trim().to_ascii_lowercase(), kind);
                }
                None => bad.push(part.to_string()),
            },
            _ => bad.push(part.to_string()),
        }
    }
    (out, bad)
}

/// The text form of the overrides, as [`parse_host_overrides`] reads it.
pub fn format_host_overrides(o: &BTreeMap<String, ForgeKind>) -> String {
    o.iter()
        .map(|(h, k)| format!("{h}={}", k.key()))
        .collect::<Vec<_>>()
        .join(", ")
}

impl RemoteForge {
    /// No remote, or a local one.
    pub fn default_plain() -> Self {
        Self {
            kind: ForgeKind::Plain,
            host: None,
            repo: String::new(),
        }
    }

    /// The repository's page on its provider's website, where its address says what that is: an
    /// Azure DevOps ssh address does not hold its page's.
    pub fn page(&self) -> Option<String> {
        use ForgeKind::*;
        if !matches!(self.kind, GitHub | GitLab | Gitea) || self.repo.is_empty() {
            return None;
        }
        Some(format!("https://{}/{}", self.host.as_ref()?, self.repo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_given_only_where_the_address_says_it() {
        let at = |kind, host: Option<&str>, repo: &str| {
            let (host, repo) = (host.map(String::from), repo.to_string());
            RemoteForge { kind, host, repo }.page()
        };
        assert_eq!(
            at(ForgeKind::GitHub, Some("github.com"), "o/r").as_deref(),
            Some("https://github.com/o/r")
        );
        assert_eq!(at(ForgeKind::AzureDevOps, Some("ssh.x"), "o/r"), None);
        assert_eq!(at(ForgeKind::GitHub, None, "o/r"), None);
        assert_eq!(RemoteForge::default_plain().page(), None);
    }

    fn none() -> BTreeMap<String, ForgeKind> {
        BTreeMap::new()
    }

    #[test]
    fn github_urls_in_every_form() {
        for u in [
            "https://github.com/o/r.git",
            "https://github.com/o/r",
            "http://github.com/o/r/",
            "git@github.com:o/r.git",
            "ssh://git@github.com/o/r.git",
            "ssh://git@github.com:22/o/r",
            "https://user:x@github.com/o/r.git",
        ] {
            let f = detect(u, &none());
            assert_eq!(f.kind, ForgeKind::GitHub, "{u}");
            assert_eq!(f.repo, "o/r", "{u}");
            assert_eq!(f.host.as_deref(), Some("github.com"));
        }
    }

    #[test]
    fn plain_git_servers_and_local_remotes_have_no_provider() {
        for u in [
            "ssh://git@git.example.org/srv/repo.git",
            "git@git.example.org:repo.git",
            "https://git.example.org/a/b.git",
            "git://example.org/r.git",
        ] {
            let f = detect(u, &none());
            assert_eq!(f.kind, ForgeKind::Plain, "{u}");
            assert!(f.host.is_some() && f.repo.is_empty(), "{u}");
        }
        for u in [
            "file:///srv/git/r.git",
            "/srv/git/r.git",
            "../r.git",
            "C:\\repos\\r.git",
            "C:/repos/r.git",
            "\\\\server\\share\\r.git",
            "",
        ] {
            assert_eq!(detect(u, &none()), RemoteForge::default_plain(), "{u:?}");
        }
        // github.com with too few parts is not a repository there.
        assert_eq!(
            detect("https://github.com/o", &none()).kind,
            ForgeKind::Plain
        );
    }

    #[test]
    fn gitlab_with_nested_groups_and_self_hosted_through_an_override() {
        let none = BTreeMap::new();
        let f = detect("git@gitlab.com:g/sub/p.git", &none);
        assert_eq!((f.kind, f.repo.as_str()), (ForgeKind::GitLab, "g/sub/p"));
        assert_eq!(detect("https://gitlab.com/p", &none).kind, ForgeKind::Plain);
        let own = "https://gitlab.example.org/team/p.git";
        assert_eq!(detect(own, &none).kind, ForgeKind::Plain, "unknown host");
        let (o, bad) = parse_host_overrides("gitlab.example.org=gitlab");
        assert!(bad.is_empty());
        let f = detect(own, &o);
        assert_eq!(f.kind, ForgeKind::GitLab);
        assert_eq!(f.host.as_deref(), Some("gitlab.example.org"));
        assert_eq!(f.repo, "team/p");
    }

    #[test]
    fn azure_devops_urls_in_every_form() {
        let none = BTreeMap::new();
        for u in [
            "https://dev.azure.com/contoso/Web/_git/app",
            "https://contoso@dev.azure.com/contoso/Web/_git/app",
            "git@ssh.dev.azure.com:v3/contoso/Web/app",
            "https://contoso.visualstudio.com/Web/_git/app",
            "https://contoso.visualstudio.com/DefaultCollection/Web/_git/app",
        ] {
            let f = detect(u, &none);
            assert_eq!(f.kind, ForgeKind::AzureDevOps, "{u}");
            assert_eq!(f.repo, "contoso/Web/app", "{u}");
        }
        assert_eq!(
            detect("https://dev.azure.com/contoso/Web", &none).kind,
            ForgeKind::Plain
        );
        // A self-hosted Azure DevOps Server through an override.
        let (o, _) = parse_host_overrides("tfs.corp=azure-devops");
        let f = detect("https://tfs.corp/Coll/Web/_git/app", &o);
        assert_eq!(
            (f.kind, f.repo.as_str()),
            (ForgeKind::AzureDevOps, "Coll/Web/app")
        );
    }

    #[test]
    fn gitea_and_forgejo_hosts() {
        let none = BTreeMap::new();
        let f = detect("git@codeberg.org:o/r.git", &none);
        assert_eq!((f.kind, f.repo.as_str()), (ForgeKind::Gitea, "o/r"));
        assert_eq!(
            detect("https://gitea.com/o/r", &none).kind,
            ForgeKind::Gitea
        );
        let (o, _) = parse_host_overrides("git.corp=gitea");
        assert_eq!(
            detect("https://git.corp/o/r.git", &o).kind,
            ForgeKind::Gitea
        );
    }

    #[test]
    fn host_overrides_read_and_write_as_text() {
        let (o, bad) = parse_host_overrides("GHE.corp=github,  git.corp=plain\nnope oops=gitlabby");
        assert_eq!(o.get("ghe.corp"), Some(&ForgeKind::GitHub));
        assert_eq!(o.get("git.corp"), Some(&ForgeKind::Plain));
        assert_eq!(bad, vec!["nope".to_string(), "oops=gitlabby".to_string()]);
        assert_eq!(format_host_overrides(&o), "ghe.corp=github, git.corp=plain");
        assert_eq!(parse_host_overrides(&format_host_overrides(&o)).0, o);
        assert!(parse_host_overrides("").0.is_empty());
    }

    #[test]
    fn a_host_override_wins() {
        let mut o = BTreeMap::new();
        o.insert("ghe.corp.example".to_string(), ForgeKind::GitHub);
        o.insert("github.com".to_string(), ForgeKind::Plain);
        let f = detect("git@ghe.corp.example:team/app.git", &o);
        assert_eq!((f.kind, f.repo.as_str()), (ForgeKind::GitHub, "team/app"));
        assert_eq!(detect("https://github.com/o/r", &o).kind, ForgeKind::Plain);
        // Hosts are matched without case or port.
        let f = detect("https://GHE.corp.example:8443/team/app", &o);
        assert_eq!(f.kind, ForgeKind::GitHub);
    }
}
