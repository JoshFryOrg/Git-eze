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

/// `gh repo create <name> --private|--public`. The name goes after the subcommand as gh expects
/// (it is checked by [`clean_name`] first, so it never starts with `-`).
pub fn create_args(name: &str, private: bool) -> Vec<String> {
    vec![
        "repo".into(),
        "create".into(),
        name.into(),
        if private { "--private" } else { "--public" }.into(),
    ]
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
    name: &str,
    private: bool,
) -> Result<String, GitError> {
    let name = clean_name(name);
    if name.is_empty() {
        return Err(GitError::Other(String::new()));
    }
    let r = super::accounts::runner_in(program, dir, log, config_dir);
    let out = r.run_async(create_args(&name, private), Mode::User).await?;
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
        let url = create(&f.program, f.dir.path(), log.clone(), None, "my app", true)
            .wait()
            .unwrap();
        assert_eq!(url, "https://github.com/me/my-app");
        assert_eq!(f.calls(), vec!["repo create my-app --private"]);
        assert_eq!(log.len(), 1);
        assert!(f.envs().iter().all(|e| e == "v1"), "gh never prompts");
        assert_eq!(create_args("x", false)[3], "--public");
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
            "x",
            true,
        )
        .wait();
        assert!(e.unwrap_err().to_string().contains("already exists"));
        assert!(
            create(
                &f.program,
                f.dir.path(),
                CommandLog::default(),
                None,
                "!!",
                true
            )
            .wait()
            .is_err()
        );
        assert_eq!(f.calls().len(), 1, "an empty name never reaches gh");
        assert_eq!(parse_created_url(b"nothing"), None);
    }
}
