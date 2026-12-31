//! "Publish this repository": a new repository on GitHub through the user's `gh`
//! (`gh repo create <name> --private`), then the app's git adds it as `origin` and pushes. gh is
//! never told `--source` or `--push`, so every change to the local repository is made by the
//! user's git through [`crate::git::Runner`], logged like any other write.

use std::path::Path;

use crate::git::{CommandLog, GitError, Mode};

/// The repository name suggested for a folder: its name, with anything GitHub refuses
/// (outside letters, digits, `-`, `_` and `.`) turned into `-`.
pub fn suggested_name(folder: &Path) -> String {
    let raw = folder
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    clean_name(&raw)
}

/// `name` as GitHub would accept it: other characters become `-`, runs of `-` fold to one, and
/// leading or trailing `-` and `.` are dropped.
pub fn clean_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        let c = if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
            c
        } else {
            '-'
        };
        if !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    out.trim_matches(|c| c == '-' || c == '.').to_string()
}

/// What to make: `owner` is an organisation, or `None` for the signed-in account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewRepo {
    pub owner: Option<String>,
    pub name: String,
    pub description: String,
    pub private: bool,
}

/// `gh repo create [owner/]<name> --private|--public [--description=<text>]`. The name goes after
/// the subcommand as gh expects (it is checked by [`clean_name`] first, so it never starts with
/// `-`); the description is joined to its flag, so one that starts with `-` is still text.
pub fn create_args(new: &NewRepo) -> Vec<String> {
    let name = match &new.owner {
        Some(owner) => format!("{owner}/{}", new.name),
        None => new.name.clone(),
    };
    let mut args = vec![
        "repo".into(),
        "create".into(),
        name,
        if new.private { "--private" } else { "--public" }.into(),
    ];
    let description = new.description.trim();
    if !description.is_empty() {
        args.push(format!("--description={description}"));
    }
    args
}

/// Where the signed-in account may make a repository.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owners {
    pub login: String,
    /// The organisations it may make one in, by name.
    pub orgs: Vec<String>,
}

const OWNERS_QUERY: &str =
    "query{viewer{login organizations(first:100){nodes{login viewerCanCreateRepositories}}}}";

/// Parses the answer to [`OWNERS_QUERY`].
pub fn parse_owners(out: &[u8]) -> Result<Owners, GitError> {
    let bad = |detail: String| GitError::Parse {
        what: "gh api graphql (organisations)",
        detail,
    };
    let v: serde_json::Value = serde_json::from_slice(out).map_err(|e| bad(e.to_string()))?;
    let viewer = &v["data"]["viewer"];
    let login = viewer["login"]
        .as_str()
        .ok_or_else(|| bad("no login".into()))?;
    let nodes = viewer["organizations"]["nodes"].as_array();
    let mut orgs: Vec<String> = (nodes.into_iter().flatten())
        .filter(|o| o["viewerCanCreateRepositories"] == true)
        .filter_map(|o| Some(o["login"].as_str()?.to_string()))
        .collect();
    orgs.sort_by_key(|o| o.to_lowercase());
    Ok(Owners {
        login: login.to_string(),
        orgs,
    })
}

/// Reads where the account (of `config_dir` when given) may make a repository.
pub async fn owners(
    program: &Path,
    dir: &Path,
    log: CommandLog,
    config_dir: Option<&Path>,
) -> Result<Owners, GitError> {
    let r = super::accounts::runner_in(program, dir, log, config_dir);
    let query = format!("query={OWNERS_QUERY}");
    let args = ["api", "graphql", "-f", &query];
    parse_owners(&r.run_async(args, Mode::Background).await?)
}

/// The new repository's address from gh's output (it prints the URL on standard output).
pub fn parse_created_url(out: &[u8]) -> Option<String> {
    String::from_utf8_lossy(out)
        .lines()
        .map(str::trim)
        .rfind(|l| l.starts_with("https://"))
        .map(str::to_string)
}

/// Creates the repository through gh (in `config_dir`'s account when given) and returns its
/// address.
pub async fn create(
    program: &Path,
    dir: &Path,
    log: CommandLog,
    config_dir: Option<&Path>,
    new: &NewRepo,
) -> Result<String, GitError> {
    let new = NewRepo {
        name: clean_name(&new.name),
        ..new.clone()
    };
    if new.name.is_empty() {
        return Err(GitError::Other(String::new()));
    }
    let r = super::accounts::runner_in(program, dir, log, config_dir);
    let out = r.run_async(create_args(&new), Mode::User).await?;
    parse_created_url(&out).ok_or_else(|| GitError::Parse {
        what: "gh repo create",
        detail: String::from_utf8_lossy(&out).into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::fake::FakeGh;
    use super::*;
    use crate::git::Wait as _;

    fn new(name: &str) -> NewRepo {
        NewRepo {
            name: name.into(),
            private: true,
            ..Default::default()
        }
    }

    #[test]
    fn names_from_folders() {
        assert_eq!(suggested_name(Path::new("/home/a/my-app")), "my-app");
        assert_eq!(suggested_name(Path::new("C:/repos/My App (2)")), "My-App-2");
        assert_eq!(clean_name("  .hidden..thing-  "), "hidden..thing");
        assert_eq!(clean_name("--x"), "x");
        assert_eq!(clean_name("é"), "");
    }

    #[test]
    fn create_runs_gh_and_reads_the_address() {
        let f = FakeGh::new();
        f.answer("repo-create", "https://github.com/me/my-app\n");
        let log = CommandLog::default();
        let url = create(&f.program, f.dir.path(), log.clone(), None, &new("my app"))
            .wait()
            .unwrap();
        assert_eq!(url, "https://github.com/me/my-app");
        assert_eq!(f.calls(), vec!["repo create my-app --private"]);
        assert_eq!(log.len(), 1);
        assert!(f.envs().iter().all(|e| e == "v1"), "gh never prompts");
        let there = NewRepo {
            owner: Some("example-org".into()),
            description: " -v is \"verbose\" ".into(),
            private: false,
            ..new("x")
        };
        assert_eq!(
            create_args(&there)[2..],
            [
                "example-org/x",
                "--public",
                "--description=-v is \"verbose\""
            ]
        );
    }

    #[test]
    fn owners_are_the_account_and_the_organisations_it_may_add_to() {
        let f = FakeGh::new();
        f.answer(
            "api-graphql",
            r#"{"data":{"viewer":{"login":"alice","organizations":{"nodes":[
                {"login":"zoo","viewerCanCreateRepositories":true},
                {"login":"readers","viewerCanCreateRepositories":false},
                {"login":"Acme","viewerCanCreateRepositories":true}]}}}}"#,
        );
        let read = owners(&f.program, f.dir.path(), CommandLog::default(), None);
        let read = read.wait().unwrap();
        assert_eq!(read.login, "alice");
        assert_eq!(read.orgs, ["Acme", "zoo"]);
        assert!(parse_owners(b"{}").is_err());
    }

    #[test]
    fn create_refusal_and_empty_name() {
        let f = FakeGh::new();
        f.fail(
            "repo-create",
            "GraphQL: Name already exists on this account",
        );
        let e = create(
            &f.program,
            f.dir.path(),
            CommandLog::default(),
            None,
            &new("x"),
        )
        .wait();
        assert!(e.unwrap_err().to_string().contains("already exists"));
        assert!(
            create(
                &f.program,
                f.dir.path(),
                CommandLog::default(),
                None,
                &new("!!")
            )
            .wait()
            .is_err()
        );
        assert_eq!(f.calls().len(), 1, "an empty name never reaches gh");
        assert_eq!(parse_created_url(b"nothing"), None);
    }
}
