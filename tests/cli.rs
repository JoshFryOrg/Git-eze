//! The built `git-eze-cli` program against throwaway settings folders and temp repositories:
//! every `--json` answer is one envelope, exit codes are the documented ones, and a setting set
//! from the command line is what the app reads back.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;

struct Env {
    _dir: tempfile::TempDir,
    root: std::path::PathBuf,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        // Canonical (macOS's /tmp is a link), without Windows' `\\?\` prefix, which git refuses.
        let root = dir.path().canonicalize().unwrap();
        let root = match root.to_str().and_then(|r| r.strip_prefix(r"\\?\")) {
            Some(plain) => std::path::PathBuf::from(plain),
            None => root,
        };
        Env { _dir: dir, root }
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_git-eze-cli"));
        c.args(args)
            .current_dir(&self.root)
            .env("GIT_EZE_CONFIG_DIR", self.root.join("config"))
            .env("GIT_EZE_CACHE_DIR", self.root.join("cache"))
            .env("GIT_EZE_DATA_DIR", self.root.join("data"))
            .env_remove("GIT_EZE_REPO")
            // Fence git off from the machine's own config, and from the home folder's repo.
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.root.join("no-global"))
            .env("GIT_CEILING_DIRECTORIES", &self.root);
        ident(&mut c);
        c
    }

    /// Runs the test's own git in `dir` (setting a repository up, checking on it).
    fn git(&self, dir: &Path, args: &[&str]) -> String {
        let mut c = Command::new("git");
        c.args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.root.join("no-global"))
            .env("GIT_CEILING_DIRECTORIES", &self.root);
        ident(&mut c);
        let out = c.output().unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// A repository with one commit (`a.txt`).
    fn repo_with_commit(&self, name: &str) -> std::path::PathBuf {
        let path = self.repo(name);
        std::fs::write(path.join("a.txt"), "one\n").unwrap();
        self.git(&path, &["add", "-A"]);
        self.git(&path, &["commit", "-q", "-m", "first"]);
        path
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }

    /// Runs with `--json` and returns (exit code, envelope).
    fn json(&self, args: &[&str]) -> (i32, Value) {
        // First, so a `--` in `args` cannot swallow it.
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = self.run(&all);
        let text = String::from_utf8(out.stdout).unwrap();
        let v: Value = serde_json::from_str(&text)
            .unwrap_or_else(|e| panic!("not one JSON object ({e}): {text:?}"));
        assert_eq!(v["schema"], "git-eze.cli/1");
        assert!(v["ok"].is_boolean());
        assert!(v["commands"].is_array());
        (out.status.code().unwrap(), v)
    }

    fn repo(&self, name: &str) -> std::path::PathBuf {
        let path = self.root.join(name);
        std::fs::create_dir_all(&path).unwrap();
        let st = Command::new("git")
            .args(["init", "-q", "-b", "main"])
            .current_dir(&path)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.root.join("no-global"))
            .status()
            .unwrap();
        assert!(st.success());
        path
    }
}

fn ident(c: &mut Command) {
    c.env("GIT_AUTHOR_NAME", "Test")
        .env("GIT_AUTHOR_EMAIL", "test@example.com")
        .env("GIT_COMMITTER_NAME", "Test")
        .env("GIT_COMMITTER_EMAIL", "test@example.com");
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn settings_set_round_trips_through_the_file_the_app_reads() {
    let env = Env::new();
    let (code, v) = env.json(&["settings", "set", "ui_scale", "125"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["command"], "settings.set");
    assert_eq!(v["data"]["changed"], true);
    let text = std::fs::read_to_string(env.root.join("config/settings.toml")).unwrap();
    assert!(text.contains("ui_scale = 125"), "{text}");
    // Setting it again changes nothing.
    let (_, v) = env.json(&["settings", "set", "ui_scale", "125"]);
    assert_eq!(v["data"]["changed"], false);
    let (_, v) = env.json(&["settings", "get", "ui_scale"]);
    assert_eq!(v["data"]["value"], 125);
    // Nested keys, and strings given as plain text.
    let (code, _) = env.json(&["settings", "set", "layout.sidebar_folded", "true"]);
    assert_eq!(code, 0);
    let (_, v) = env.json(&["settings", "set", "pull_mode", "rebase"]);
    assert_eq!(v["data"]["value"], "rebase");
}

#[test]
fn the_command_line_moves_old_account_folders_like_the_app() {
    let env = Env::new();
    let old = env.root.join("data/gh-accounts/1");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("hosts.yml"), "x").unwrap();
    // A dry run changes nothing.
    env.json(&["--dry-run", "settings", "get", "ui_scale"]);
    assert!(old.exists());
    let (code, v) = env.json(&["settings", "get", "ui_scale"]);
    assert_eq!(code, 0, "{v}");
    assert!(!old.exists());
    let moved = env.root.join("data/forge-accounts/github/1/hosts.yml");
    assert_eq!(std::fs::read_to_string(moved).unwrap(), "x");
}

#[test]
fn bad_keys_and_values_are_usage_errors() {
    let env = Env::new();
    let (code, v) = env.json(&["settings", "get", "no_such_key"]);
    assert_eq!(code, 2);
    assert_eq!(v["error"]["code"], "unknown_key");
    assert!(v["error"]["hint"].as_str().unwrap().contains("ui_scale"));
    let (code, v) = env.json(&["settings", "set", "theme", "purple"]);
    assert_eq!(code, 2);
    assert_eq!(v["error"]["code"], "bad_value");
    let (code, v) = env.json(&["settings", "frobnicate"]);
    assert_eq!(code, 2);
    assert_eq!(v["ok"], false);
    // Nothing was written by any of them.
    assert!(!env.root.join("config/settings.toml").exists());
}

#[test]
fn reset_of_everything_needs_yes_and_dry_run_changes_nothing() {
    let env = Env::new();
    env.json(&["settings", "set", "no_avatars", "true"]);
    let (code, v) = env.json(&["settings", "reset"]);
    assert_eq!(code, 3);
    assert_eq!(v["error"]["code"], "needs_confirm");
    assert_eq!(v["data"]["keys"][0], "no_avatars");
    let (code, v) = env.json(&["settings", "reset", "--dry-run"]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["dry_run"], true);
    let (_, v) = env.json(&["settings", "get", "no_avatars"]);
    assert_eq!(v["data"]["value"], true);
    let (code, _) = env.json(&["settings", "reset", "--yes"]);
    assert_eq!(code, 0);
    let (_, v) = env.json(&["settings", "get", "no_avatars"]);
    assert_eq!(v["data"]["value"], false);
}

#[test]
fn theme_commands() {
    let env = Env::new();
    let (_, v) = env.json(&["theme", "get"]);
    assert_eq!(v["data"]["theme"], "dark");
    let (_, v) = env.json(&["theme", "set", "light"]);
    assert_eq!(v["data"]["changed"], true);
    let (_, v) = env.json(&["theme", "toggle"]);
    assert_eq!(v["data"]["theme"], "midnight");
    let (code, _) = env.json(&["theme", "set", "purple"]);
    assert_eq!(code, 2);
}

#[test]
fn repositories_pin_unpin_forget_and_info() {
    let env = Env::new();
    let repo = env.repo("work");
    let (code, v) = env.json(&["repo", "pin", "--repo", s(&repo)]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["changed"], true);
    assert!(
        !v["commands"].as_array().unwrap().is_empty(),
        "git calls are listed"
    );
    let (_, v) = env.json(&["repo", "pin", "--repo", s(&repo)]);
    assert_eq!(v["data"]["changed"], false);
    let (_, v) = env.json(&["repo", "list", "--pinned"]);
    assert_eq!(v["data"]["repos"].as_array().unwrap().len(), 1);
    let (_, v) = env.json(&["repo", "info", "--repo", s(&repo)]);
    assert_eq!(v["data"]["branch"], "main");
    assert_eq!(v["data"]["pinned"], true);
    // Its alias: set, read back, listed, and taken off.
    let alias = |args: &[&str]| {
        let (code, v) = env.json(&[&["repo", "alias", "--repo", s(&repo)], args].concat());
        assert_eq!(code, 0, "{v}");
        v["data"].clone()
    };
    assert_eq!(alias(&["Day job", "--dry-run"])["changed"], true);
    assert_eq!(alias(&[])["name"], "work", "a dry run saves nothing");
    assert_eq!(alias(&["Day job"])["name"], "Day job");
    assert_eq!(alias(&["Day job"])["changed"], false);
    let (_, v) = env.json(&["repo", "list"]);
    assert_eq!(v["data"]["repos"][0]["name"], "Day job");
    assert_eq!(alias(&["--clear"])["name"], "work");
    assert!(alias(&[])["alias"].is_null());
    // A repository's own settings.
    let (code, _) = env.json(&[
        "settings",
        "set",
        "pinned_branch",
        "refs/heads/main",
        "--repo",
        s(&repo),
    ]);
    assert_eq!(code, 0);
    let (_, v) = env.json(&["settings", "get", "pinned_branch", "--repo", s(&repo)]);
    assert_eq!(v["data"]["value"], "refs/heads/main");
    let (_, v) = env.json(&["repo", "forget", s(&repo)]);
    assert_eq!(v["data"]["changed"], true);
    let (_, v) = env.json(&["repo", "list"]);
    assert!(v["data"]["repos"].as_array().unwrap().is_empty());
    // GIT_EZE_REPO stands in for --repo.
    let out = env
        .cmd(&["repo", "info", "--json"])
        .env("GIT_EZE_REPO", &repo)
        .output()
        .unwrap();
    assert!(out.status.success());
}

#[test]
fn a_folder_that_is_no_repository_is_not_found() {
    let env = Env::new();
    std::fs::create_dir_all(env.root.join("plain")).unwrap();
    let (code, v) = env.json(&["repo", "info", "--repo", s(&env.root.join("plain"))]);
    assert_eq!(code, 4);
    assert_eq!(v["error"]["code"], "not_a_repo");
}

#[test]
fn discovery_lists_every_command_and_exit_code() {
    let env = Env::new();
    let (_, v) = env.json(&["schema"]);
    let ids: Vec<&str> = v["data"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    for id in [
        "settings.set",
        "settings.reset",
        "theme.set",
        "repo.pin",
        "schema",
    ] {
        assert!(ids.contains(&id), "{id}");
    }
    assert_eq!(v["data"]["exit_codes"].as_array().unwrap().len(), 9);
    let set = v["data"]["commands"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "settings.set")
        .unwrap();
    assert_eq!(set["args"].as_array().unwrap().len(), 2);
    let (_, v) = env.json(&["help", "settings"]);
    assert_eq!(v["data"]["commands"].as_array().unwrap().len(), 5);
    let (_, v) = env.json(&["version"]);
    assert_eq!(v["data"]["cli_schema"], "git-eze.cli/1");
    let (_, v) = env.json(&["settings", "path"]);
    assert_eq!(v["data"]["overridden"], true);
    // Plain output for a person, and --help.
    let out = env.run(&["--help"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("settings"));
}

#[test]
fn the_app_program_passes_commands_to_the_command_line() {
    let env = Env::new();
    let out = Command::new(env!("CARGO_BIN_EXE_git-eze"))
        .args(["theme", "get", "--json"])
        .current_dir(&env.root)
        .env("GIT_EZE_CONFIG_DIR", env.root.join("config"))
        .output()
        .unwrap();
    assert!(out.status.success());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["command"], "theme.get");
}

#[test]
fn stage_commit_log_and_diff() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    std::fs::write(r.join("a.txt"), "two\n").unwrap();
    std::fs::write(r.join("b.txt"), "new\n").unwrap();
    let (_, v) = env.json(&["status", "--repo", repo]);
    assert_eq!(v["data"]["branch"]["head"], "main");
    assert_eq!(v["data"]["files"].as_array().unwrap().len(), 2);
    let (_, v) = env.json(&["diff", "--repo", repo, "--", "a.txt"]);
    assert!(
        v["data"]["files"][0]["patch"]
            .as_str()
            .unwrap()
            .contains("+two")
    );
    let (code, v) = env.json(&["commit", "-m", "x", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    assert_eq!(v["error"]["code"], "nothing_staged");
    let (_, v) = env.json(&["stage", "a.txt", "--repo", repo]);
    assert_eq!(v["data"]["changed"], true);
    let (_, v) = env.json(&["stage", "a.txt", "--repo", repo]);
    assert_eq!(v["data"]["changed"], false);
    let (code, _) = env.json(&["stage", "nope.txt", "--repo", repo]);
    assert_eq!(code, 4);
    let (_, v) = env.json(&["diff", "--staged", "--repo", repo]);
    assert_eq!(v["data"]["files"].as_array().unwrap().len(), 1);
    // A dry-run commit changes nothing and lists the command it would run.
    let (code, v) = env.json(&["commit", "-m", "second", "--dry-run", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    let cmds = v["commands"].as_array().unwrap();
    assert!(
        cmds.iter()
            .any(|c| c["dry_run"] == true && c["command"].as_str().unwrap().contains("commit -F"))
    );
    assert_eq!(env.git(&r, &["rev-list", "--count", "HEAD"]).trim(), "1");
    let (code, v) = env.json(&["commit", "-m", "second", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["subject"], "second");
    let (_, v) = env.json(&["log", "--repo", repo]);
    assert_eq!(v["data"]["commits"][0]["subject"], "second");
    assert_eq!(v["data"]["commits"].as_array().unwrap().len(), 2);
    let (code, _) = env.json(&["log", "--repo", repo, "--", "--all"]);
    assert_eq!(code, 2);
    // Amend needs --yes.
    let (code, _) = env.json(&["commit", "--amend", "-m", "again", "--repo", repo]);
    assert_eq!(code, 3);
    let (_, v) = env.json(&["unstage", "--all", "--repo", repo]);
    assert_eq!(v["data"]["changed"], false);
}

#[test]
fn discard_needs_yes_and_a_dry_run_touches_nothing() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    std::fs::write(r.join("a.txt"), "changed\n").unwrap();
    let (code, v) = env.json(&["discard", "a.txt", "--repo", repo]);
    assert_eq!(code, 3);
    assert_eq!(v["data"]["paths"][0], "a.txt");
    let (code, v) = env.json(&["discard", "a.txt", "--dry-run", "--repo", repo]);
    assert_eq!(code, 0);
    assert!(
        v["commands"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["dry_run"] == true)
    );
    assert_eq!(
        std::fs::read_to_string(r.join("a.txt")).unwrap(),
        "changed\n"
    );
    let (code, _) = env.json(&["discard", "a.txt", "--yes", "--repo", repo]);
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "one\n");
    let (code, _) = env.json(&["discard", "a.txt", "--yes", "--repo", repo]);
    assert_eq!(code, 4);
}

#[test]
fn branches_tags_and_checkout() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    let (_, v) = env.json(&["branch", "create", "side", "--repo", repo]);
    assert_eq!(v["data"]["changed"], true);
    let (_, v) = env.json(&["branch", "create", "side", "--repo", repo]);
    assert_eq!(v["data"]["changed"], false);
    let (code, _) = env.json(&["branch", "create", "-bad", "--repo", repo]);
    assert_eq!(code, 2);
    let (_, v) = env.json(&["checkout", "side", "--repo", repo]);
    assert_eq!(v["data"]["branch"], "side");
    let (_, v) = env.json(&["checkout", "side", "--repo", repo]);
    assert_eq!(v["data"]["changed"], false);
    // A commit only on side: deleting it unmerged needs --yes and --force.
    std::fs::write(r.join("s.txt"), "s\n").unwrap();
    env.json(&["commit", "--all", "-m", "on side", "--repo", repo]);
    env.json(&["checkout", "main", "--repo", repo]);
    let (code, _) = env.json(&["branch", "delete", "side", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, v) = env.json(&["branch", "delete", "side", "--yes", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    assert_eq!(v["error"]["code"], "unmerged");
    let (code, _) = env.json(&[
        "branch", "delete", "side", "--yes", "--force", "--repo", repo,
    ]);
    assert_eq!(code, 0);
    let (code, _) = env.json(&["checkout", "nope", "--repo", repo]);
    assert_eq!(code, 4);
    let (_, v) = env.json(&["tag", "create", "v1", "-m", "release", "--repo", repo]);
    assert_eq!(v["data"]["annotated"], true);
    let (_, v) = env.json(&["tag", "list", "--repo", repo]);
    assert_eq!(v["data"]["tags"][0]["name"], "v1");
    let (code, _) = env.json(&["tag", "delete", "v1", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, _) = env.json(&["tag", "delete", "v1", "--yes", "--repo", repo]);
    assert_eq!(code, 0);
    let (_, v) = env.json(&["checkout", "HEAD", "--detach", "--repo", repo]);
    assert_eq!(v["data"]["detached"], true);
}

#[test]
fn stashes_undo_redo_and_a_bare_remote() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    // Stash.
    std::fs::write(r.join("a.txt"), "wip\n").unwrap();
    let (_, v) = env.json(&["stash", "save", "-m", "wip", "--repo", repo]);
    assert_eq!(v["data"]["changed"], true);
    let (_, v) = env.json(&["stash", "save", "--repo", repo]);
    assert_eq!(v["data"]["changed"], false);
    let (_, v) = env.json(&["stash", "list", "--repo", repo]);
    assert_eq!(v["data"]["stashes"].as_array().unwrap().len(), 1);
    let (code, _) = env.json(&["stash", "drop", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, _) = env.json(&["stash", "pop", "0", "--repo", repo]);
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "wip\n");
    // Undo a commit, then redo it.
    let (code, v) = env.json(&["commit", "--all", "-m", "two", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    let two = env.git(&r, &["rev-parse", "HEAD"]);
    let (code, v) = env.json(&["undo", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_ne!(env.git(&r, &["rev-parse", "HEAD"]), two);
    let (code, v) = env.json(&["redo", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(env.git(&r, &["rev-parse", "HEAD"]), two);
    let (code, _) = env.json(&["redo", "--repo", repo]);
    assert_eq!(code, 5);
    // A local bare remote: add, push (sets the upstream), then undo refuses past the push.
    let bare = env.root.join("remote.git");
    env.git(&env.root, &["init", "-q", "--bare", s(&bare)]);
    let (_, v) = env.json(&["remote", "add", "origin", s(&bare), "--repo", repo]);
    assert_eq!(v["data"]["changed"], true);
    let (_, v) = env.json(&["remote", "add", "origin", s(&bare), "--repo", repo]);
    assert_eq!(v["data"]["changed"], false);
    let (code, v) = env.json(&["push", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["set_upstream"], true);
    assert_eq!(env.git(&bare, &["rev-parse", "main"]), two);
    let (code, v) = env.json(&["undo", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    assert_eq!(v["error"]["code"], "pushed");
    let (code, _) = env.json(&["fetch", "--repo", repo]);
    assert_eq!(code, 0);
    let (code, v) = env.json(&["pull", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    let (code, _) = env.json(&["push", "--force-with-lease", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, _) = env.json(&[
        "remote",
        "set-url",
        "origin",
        "https://example.invalid/x.git",
        "--repo",
        repo,
    ]);
    assert_eq!(code, 0);
    let (code, _) = env.json(&["remote", "remove", "origin", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, _) = env.json(&["remote", "remove", "origin", "--yes", "--repo", repo]);
    assert_eq!(code, 0);
}

#[test]
fn a_merge_conflict_stops_with_exit_8_then_abort_and_continue() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    env.git(&r, &["switch", "-q", "-c", "side"]);
    std::fs::write(r.join("a.txt"), "side\n").unwrap();
    env.git(&r, &["commit", "-q", "-am", "side"]);
    env.git(&r, &["switch", "-q", "main"]);
    std::fs::write(r.join("a.txt"), "main\n").unwrap();
    env.git(&r, &["commit", "-q", "-am", "main"]);
    let (code, v) = env.json(&["merge", "side", "--repo", repo]);
    assert_eq!(code, 8, "{v}");
    assert_eq!(v["error"]["code"], "conflict");
    let (code, v) = env.json(&["rebase", "side", "--repo", repo]);
    assert_eq!(code, 5);
    assert_eq!(v["error"]["code"], "in_progress");
    let (code, _) = env.json(&["abort", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, _) = env.json(&["abort", "--yes", "--repo", repo]);
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "main\n");
    // Again, resolved by hand and continued.
    env.json(&["merge", "side", "--repo", repo]);
    std::fs::write(r.join("a.txt"), "both\n").unwrap();
    env.json(&["stage", "a.txt", "--repo", repo]);
    let (code, v) = env.json(&["continue", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    let (code, _) = env.json(&["continue", "--repo", repo]);
    assert_eq!(code, 5);
    let (_, v) = env.json(&["log", "--limit", "1", "--repo", repo]);
    assert_eq!(
        v["data"]["commits"][0]["parents"].as_array().unwrap().len(),
        2
    );
}

#[test]
fn reset_drop_revert_cherry_pick_worktrees_and_file_history() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    for n in ["2", "3"] {
        std::fs::write(r.join("a.txt"), format!("{n}\n")).unwrap();
        env.git(&r, &["commit", "-q", "-am", n]);
    }
    let (code, v) = env.json(&["reset", "HEAD~1", "--hard", "--repo", repo]);
    assert_eq!(code, 3);
    assert_eq!(v["data"]["commits_left_behind"], 1);
    let (code, _) = env.json(&["reset", "HEAD~1", "--hard", "--dry-run", "--repo", repo]);
    assert_eq!(code, 0);
    assert_eq!(env.git(&r, &["rev-list", "--count", "HEAD"]).trim(), "3");
    let (code, v) = env.json(&["reset", "HEAD~1", "--soft", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(env.git(&r, &["rev-list", "--count", "HEAD"]).trim(), "2");
    env.git(&r, &["commit", "-q", "-m", "3 again"]);
    let (code, v) = env.json(&["revert", "HEAD", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "2\n");
    let (code, _) = env.json(&["drop", "HEAD", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, v) = env.json(&["drop", "HEAD", "--yes", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "3\n");
    let (code, v) = env.json(&["drop", "HEAD~2", "--yes", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    // A commit on another branch, copied over.
    env.git(&r, &["switch", "-q", "-c", "side"]);
    std::fs::write(r.join("b.txt"), "b\n").unwrap();
    env.git(&r, &["add", "b.txt"]);
    env.git(&r, &["commit", "-q", "-m", "b"]);
    env.git(&r, &["switch", "-q", "main"]);
    let (code, v) = env.json(&["cherry-pick", "side", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert!(r.join("b.txt").exists());
    // Worktrees.
    let wt = env.root.join("wt");
    let (code, v) = env.json(&[
        "worktree",
        "add",
        s(&wt),
        "--new",
        "feature",
        "--repo",
        repo,
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = env.json(&["worktree", "list", "--repo", repo]);
    assert_eq!(v["data"]["worktrees"].as_array().unwrap().len(), 2);
    let (code, _) = env.json(&[
        "worktree",
        "add",
        s(&env.root.join("wt2")),
        "feature",
        "--repo",
        repo,
    ]);
    assert_eq!(code, 5);
    std::fs::write(wt.join("dirty.txt"), "x").unwrap();
    let (code, v) = env.json(&["worktree", "remove", s(&wt), "--yes", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    let (code, v) = env.json(&[
        "worktree",
        "remove",
        s(&wt),
        "--yes",
        "--force",
        "--repo",
        repo,
    ]);
    assert_eq!(code, 0, "{v}");
    assert!(!wt.exists());
    let (_, v) = env.json(&["file-history", "a.txt", "--repo", repo]);
    assert!(v["data"]["commits"].as_array().unwrap().len() >= 3);
}

#[test]
fn conflicts_list_take_resolve_and_unresolve() {
    let env = Env::new();
    let r = env.repo_with_commit("c");
    let repo = s(&r);
    env.git(&r, &["switch", "-q", "-c", "side"]);
    std::fs::write(r.join("a.txt"), "side\n").unwrap();
    env.git(&r, &["commit", "-q", "-am", "side"]);
    env.git(&r, &["switch", "-q", "main"]);
    std::fs::write(r.join("a.txt"), "main\n").unwrap();
    env.git(&r, &["commit", "-q", "-am", "main"]);
    let (code, _) = env.json(&["merge", "side", "--repo", repo]);
    assert_eq!(code, 8);
    let (code, v) = env.json(&["conflict", "list", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["conflicts"][0]["path"], "a.txt");
    assert_eq!(v["data"]["conflicts"][0]["kind"], "text");
    assert_eq!(v["data"]["conflicts"][0]["markers"], 1);
    // Markers left: resolve refuses without --yes.
    let (code, v) = env.json(&["conflict", "resolve", "a.txt", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    let (code, _) = env.json(&["conflict", "take", "theirs", "a.txt", "--repo", repo]);
    assert_eq!(code, 0);
    assert_eq!(std::fs::read_to_string(r.join("a.txt")).unwrap(), "side\n");
    let (code, v) = env.json(&["conflict", "list", "--repo", repo]);
    assert_eq!(code, 0);
    assert_eq!(v["data"]["conflicts"].as_array().unwrap().len(), 0);
    let (code, _) = env.json(&["conflict", "unresolve", "a.txt", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, _) = env.json(&["conflict", "unresolve", "a.txt", "--yes", "--repo", repo]);
    assert_eq!(code, 0);
    let (code, v) = env.json(&["conflict", "take", "ours", "nope.txt", "--repo", repo]);
    assert_eq!(code, 4, "{v}");
    std::fs::write(r.join("a.txt"), "both\n").unwrap();
    let (code, _) = env.json(&["conflict", "resolve", "a.txt", "--repo", repo]);
    assert_eq!(code, 0);
}

#[test]
fn interactive_rebase_from_a_todo_file() {
    let env = Env::new();
    let r = env.repo_with_commit("i");
    let repo = s(&r);
    for n in ["two", "three", "four"] {
        std::fs::write(r.join(format!("{n}.txt")), n).unwrap();
        env.git(&r, &["add", "-A"]);
        env.git(&r, &["commit", "-q", "-m", n]);
    }
    let ids: Vec<String> = env
        .git(&r, &["log", "--reverse", "--format=%h", "HEAD~3..HEAD"])
        .lines()
        .map(str::to_string)
        .collect();
    let todo = env.root.join("todo.txt");
    let msg = env.root.join("msg.txt");
    std::fs::write(&msg, "three, reworded\n").unwrap();
    // Drop "two" and reword "three": a drop needs --yes.
    std::fs::write(
        &todo,
        format!("drop {}\nreword {}\npick {}\n", ids[0], ids[1], ids[2]),
    )
    .unwrap();
    let base = "HEAD~3";
    let t = s(&todo);
    let m = format!("{}={}", ids[1], s(&msg));
    let args = [
        "rebase",
        base,
        "-i",
        "--todo",
        t,
        "--message",
        &m,
        "--repo",
        repo,
    ];
    let (code, v) = env.json(&args);
    assert_eq!(code, 3, "{v}");
    let mut dry = args.to_vec();
    dry.push("--dry-run");
    let (code, v) = env.json(&dry);
    assert_eq!(code, 0, "{v}");
    assert_eq!(env.git(&r, &["rev-list", "--count", "HEAD"]).trim(), "4");
    let mut yes = args.to_vec();
    yes.push("--yes");
    let (code, v) = env.json(&yes);
    assert_eq!(code, 0, "{v}");
    let subjects = env.git(&r, &["log", "--format=%s"]);
    assert_eq!(subjects, "four\nthree, reworded\nfirst\n");
    // A todo that leaves a commit out is a usage error naming the commits.
    std::fs::write(&todo, "pick 0000000\n").unwrap();
    let (code, _) = env.json(&["rebase", "HEAD~2", "-i", "--todo", t, "--repo", repo]);
    assert_eq!(code, 2);
}

#[test]
fn search_blame_and_compare() {
    let env = Env::new();
    let r = env.repo_with_commit("s");
    let repo = s(&r);
    env.git(&r, &["switch", "-q", "-c", "side"]);
    std::fs::write(r.join("a.txt"), "one\ntwo\n").unwrap();
    env.git(&r, &["commit", "-q", "-am", "Add the second line"]);
    let (code, v) = env.json(&["search", "second", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["commits"].as_array().unwrap().len(), 1);
    assert_eq!(v["data"]["commits"][0]["subject"], "Add the second line");
    let (_, v) = env.json(&["search", "Test", "--author", "--repo", repo]);
    assert_eq!(v["data"]["commits"].as_array().unwrap().len(), 2, "{v}");
    let (code, v) = env.json(&["blame", "a.txt", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["lines"][1]["text"], "two");
    assert_eq!(v["data"]["lines"][1]["summary"], "Add the second line");
    let (code, v) = env.json(&["compare", "main", "side", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["count_b"], 1);
    assert_eq!(v["data"]["count_a"], 0);
    assert_eq!(v["data"]["files"][0]["path"], "a.txt");
    let (code, _) = env.json(&["compare", "main", "nope", "--repo", repo]);
    assert_eq!(code, 4);
}

#[test]
fn show_summarises_a_binary_change() {
    let env = Env::new();
    let r = env.repo_with_commit("p");
    let repo = s(&r);
    let png = |w: u32, h: u32| {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend_from_slice(&w.to_be_bytes());
        b.extend_from_slice(&h.to_be_bytes());
        b.extend_from_slice(&[8, 6, 0, 0, 0, 0]);
        b
    };
    std::fs::write(r.join("logo.png"), png(16, 8)).unwrap();
    env.git(&r, &["add", "logo.png"]);
    env.git(&r, &["commit", "-q", "-m", "logo"]);
    std::fs::write(r.join("logo.png"), png(32, 16)).unwrap();
    env.git(&r, &["commit", "-q", "-am", "bigger logo"]);
    let (code, v) = env.json(&["show", "--repo", repo, "HEAD", "--", "logo.png"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["old"]["kind"], "png");
    assert_eq!(v["data"]["old"]["image"]["width"], 16);
    assert_eq!(v["data"]["new"]["image"]["height"], 16);
    assert!(v["data"]["entries"].is_null());
    let (code, v) = env.json(&["show", "HEAD~1", "logo.png", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["old"].is_null(), "added in that commit");
    let (code, _) = env.json(&["show", "HEAD", "nope.png", "--repo", repo]);
    assert_eq!(code, 4);
    let (code, _) = env.json(&["show", "nope", "logo.png", "--repo", repo]);
    assert_eq!(code, 4);
}

#[test]
fn submodules_lfs_and_github_without_a_github_remote() {
    let env = Env::new();
    let r = env.repo_with_commit("l");
    let repo = s(&r);
    let (code, v) = env.json(&["submodule", "list", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["submodules"].as_array().unwrap().len(), 0);
    // Works whether or not git lfs is installed here: status says which.
    let (code, v) = env.json(&["lfs", "status", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    if v["data"]["installed"] == false {
        let (code, _) = env.json(&["lfs", "track", "*.psd", "--repo", repo]);
        assert_eq!(code, 6);
    }
    // No origin on a provider: refused in plain terms, nothing sent to any CLI.
    let (code, v) = env.json(&["pr", "list", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    assert_eq!(v["error"]["code"], "no_provider");
    let (code, v) = env.json(&["folder-view", "list", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    let (code, _) = env.json(&["update", "install", "josh"]);
    assert_eq!(code, 3);
    let (code, v) = env.json(&["update", "commands"]);
    assert_eq!(code, 0, "{v}");
}

#[test]
fn window_and_tab_commands_need_the_running_app() {
    let env = Env::new();
    let (code, v) = env.json(&["tab", "list"]);
    assert_eq!(code, 7, "{v}");
    assert_eq!(v["error"]["code"], "gui_not_running");
    let (code, _) = env.json(&["log-commands"]);
    assert_eq!(code, 7);
    let (code, _) = env.json(&["log-commands", "--follow"]);
    assert_eq!(code, 7);
}

/// The server half run headless (no window), as the app runs it, answering the built program.
#[test]
fn the_command_line_talks_to_a_headless_control_server() {
    use git_eze::control::{Refusal, Request};
    let env = Env::new();
    let r = env.repo_with_commit("live");
    let data = env.root.join("data");
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<Request>::new()));
    let log = seen.clone();
    let handle: std::sync::Arc<dyn Fn(Request) -> Result<Value, Refusal> + Send + Sync> =
        std::sync::Arc::new(move |req: Request| {
            log.lock().unwrap().push(req.clone());
            match req {
                Request::TabList => Ok(serde_json::json!({"tabs": [
                    {"id": 5, "window": 1, "path": "x", "title": "x", "active": true}]})),
                Request::TabFocus { id: 99 } => Err(Refusal {
                    code: "not_found".into(),
                    message: "there is no tab 99".into(),
                }),
                _ => Ok(serde_json::json!({})),
            }
        });
    git_eze::control::start(&data, handle).unwrap();
    let (code, v) = env.json(&["tab", "list"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["tabs"][0]["id"], 5);
    let (code, v) = env.json(&["tab", "focus", "99"]);
    assert_eq!(code, 4, "{v}");
    // `repo open` sends the repository's top folder, found through git, from a subfolder.
    std::fs::create_dir(r.join("sub")).unwrap();
    let (code, v) = env.json(&["repo", "open", s(&r.join("sub"))]);
    assert_eq!(code, 0, "{v}");
    let (code, _) = env.json(&["tab", "move", "5", "--new-window"]);
    assert_eq!(code, 0);
    // `workspace open` sends the workspace's repositories in one request.
    let (code, v) = env.json(&["workspace", "save", "live", s(&r)]);
    assert_eq!(code, 0, "{v}");
    let (code, v) = env.json(&["workspace", "open", "live"]);
    assert_eq!(code, 0, "{v}");
    let seen = seen.lock().unwrap();
    assert!(seen.contains(&Request::WorkspaceOpen {
        paths: vec![r.clone()]
    }));
    let opened = seen.iter().find_map(|q| match q {
        Request::TabOpen { path, .. } => Some(path.clone()),
        _ => None,
    });
    assert_eq!(opened.unwrap(), r);
    assert!(seen.contains(&Request::TabMove {
        id: 5,
        window: None
    }));
    // A token from another start is refused: the file is rewritten with a wrong one.
    let mut info = git_eze::control::read_info(&data).unwrap();
    info.token = "0".repeat(64);
    git_eze::control::write_info(&data, &info).unwrap();
    let (code, v) = env.json(&["tab", "list"]);
    assert_eq!(code, 1, "{v}");
}

/// `log-commands --follow` prints only the commands that appear after it starts, one JSON object
/// per line, until it is stopped.
#[test]
fn log_commands_follow_streams_new_commands() {
    use git_eze::control::{Refusal, Request};
    use std::io::BufRead as _;
    let env = Env::new();
    let data = env.root.join("data");
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let n = calls.clone();
    let handle: std::sync::Arc<dyn Fn(Request) -> Result<Value, Refusal> + Send + Sync> =
        std::sync::Arc::new(move |req: Request| match req {
            Request::LogCommands => {
                // One more command each time it is asked.
                let k = n.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                let cmds: Vec<Value> = (0..k)
                    .map(|i| {
                        serde_json::json!({"window": 1, "tab": 1, "index": i,
                        "command": format!("git cmd{i}"), "exit": 0, "ms": 1,
                        "background": true})
                    })
                    .collect();
                Ok(serde_json::json!({"commands": cmds}))
            }
            _ => Ok(serde_json::json!({})),
        });
    git_eze::control::start(&data, handle).unwrap();
    let mut child = env
        .cmd(&["--json", "log-commands", "--follow"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let first: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    let second: Value = serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
    let _ = child.kill();
    let _ = child.wait();
    // The one command there at the start is not printed; the next ones are, in order.
    assert_eq!(first["command"], "git cmd1");
    assert_eq!(second["command"], "git cmd2");
}

#[test]
fn suggest_follows_the_repository_state() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    let ids = |v: &Value| -> Vec<String> {
        v["data"]["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_string())
            .collect()
    };
    let (code, v) = env.json(&["suggest", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert!(ids(&v).is_empty(), "{v}");
    std::fs::write(r.join("a.txt"), "two\n").unwrap();
    env.git(&r, &["add", "a.txt"]);
    let (_, v) = env.json(&["suggest", "--repo", repo]);
    assert_eq!(ids(&v), ["commit"]);
    assert_eq!(v["data"]["suggestions"][0]["command"], "commit-staged");
    env.git(&r, &["commit", "-q", "-m", "two"]);
    env.git(&r, &["checkout", "-q", "--detach", "HEAD~1"]);
    let (_, v) = env.json(&["suggest", "--repo", repo]);
    assert_eq!(ids(&v), ["create-branch"]);
}

#[test]
fn stage_and_unstage_single_lines() {
    let env = Env::new();
    let r = env.repo("w");
    let repo = s(&r);
    std::fs::write(r.join("f.txt"), "a\nb\nc\n").unwrap();
    env.git(&r, &["add", "f.txt"]);
    env.git(&r, &["commit", "-q", "-m", "first"]);
    std::fs::write(r.join("f.txt"), "A\nb\nC\n").unwrap();
    let (code, v) = env.json(&["stage", "f.txt", "--lines", "3", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["lines"], 2);
    assert_eq!(env.git(&r, &["show", ":f.txt"]), "a\nb\nC\n");
    let (code, v) = env.json(&["unstage", "f.txt", "--lines", "3-3", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(env.git(&r, &["show", ":f.txt"]), "a\nb\nc\n");
    let (code, _) = env.json(&["stage", "f.txt", "--lines", "x", "--repo", repo]);
    assert_eq!(code, 2);
}

#[test]
fn stacks_mark_rebase_and_forget() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    env.git(&r, &["switch", "-q", "-c", "a"]);
    std::fs::write(r.join("a"), "a\n").unwrap();
    env.git(&r, &["add", "a"]);
    env.git(&r, &["commit", "-q", "-m", "a"]);
    env.git(&r, &["switch", "-q", "-c", "b"]);
    std::fs::write(r.join("b"), "b\n").unwrap();
    env.git(&r, &["add", "b"]);
    env.git(&r, &["commit", "-q", "-m", "b"]);
    env.git(&r, &["switch", "-q", "main"]);
    std::fs::write(r.join("m"), "m\n").unwrap();
    env.git(&r, &["add", "m"]);
    env.git(&r, &["commit", "-q", "-m", "m"]);
    let (code, v) = env.json(&["stack", "mark", "b", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(
        v["data"]["stack"]["branches"],
        serde_json::json!(["a", "b"])
    );
    assert_eq!(
        env.git(&r, &["config", "--local", "branch.a.stackParent"])
            .trim(),
        "main"
    );
    assert_eq!(
        env.git(&r, &["config", "--local", "branch.b.stackParent"])
            .trim(),
        "a"
    );
    let (_, v) = env.json(&["stack", "list", "--repo", repo]);
    assert_eq!(v["data"]["stacks"][0]["base"], "main");
    let (code, _) = env.json(&["stack", "rebase", "a", "--repo", repo]);
    assert_eq!(code, 3);
    let (code, v) = env.json(&["stack", "rebase", "a", "--yes", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    env.git(&r, &["merge-base", "--is-ancestor", "main", "a"]);
    env.git(&r, &["merge-base", "--is-ancestor", "a", "b"]);
    let (code, _) = env.json(&["stack", "forget", "b", "--repo", repo]);
    assert_eq!(code, 0);
    let (code, _) = env.json(&["stack", "rebase", "a", "--yes", "--repo", repo]);
    assert_eq!(code, 4);
}

#[test]
fn stacks_import_settings_only_after_success_and_keep_them_in_a_dry_run() {
    use git_eze::app::settings::Settings;
    use git_eze::git::{CommandLog, repo::Repo, stack::Stack};

    let env = Env::new();
    let r = env.repo_with_commit("legacy");
    env.git(&r, &["branch", "a"]);
    env.git(&r, &["branch", "b"]);
    let root = smol::block_on(Repo::open(Path::new("git"), &r, &CommandLog::default()))
        .unwrap()
        .root;
    let file = env.root.join("config/settings.toml");
    let mut settings = Settings::default();
    settings.update_repo(&root, |p| {
        p.stacks.push(Stack {
            base: "main".into(),
            branches: vec!["a".into(), "b".into()],
        })
    });
    settings.save_to(&file).unwrap();
    let saved = std::fs::read(&file).unwrap();

    let (code, out) = env.json(&["stack", "list", "--dry-run", "--repo", s(&r)]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        out["data"]["stacks"][0]["branches"],
        serde_json::json!(["a", "b"])
    );
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    assert!(
        !env.git(&r, &["config", "--local", "--list"])
            .contains("stackparent")
    );

    env.git(&r, &["config", "--local", "branch.b.stackParent", "main"]);
    let (code, _) = env.json(&["stack", "list", "--repo", s(&r)]);
    assert_ne!(code, 0);
    assert_eq!(std::fs::read(&file).unwrap(), saved);
    env.git(
        &r,
        &["config", "--local", "--unset-all", "branch.b.stackParent"],
    );

    let (code, out) = env.json(&["stack", "list", "--repo", s(&r)]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        out["data"]["stacks"][0]["branches"],
        serde_json::json!(["a", "b"])
    );
    assert!(Settings::load_from(&file).repo(&root).stacks.is_empty());
    assert_eq!(
        env.git(&r, &["config", "--local", "branch.b.stackParent"])
            .trim(),
        "a"
    );
}

#[test]
fn commit_help_reads_the_branch_key_and_the_template() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    env.git(&r, &["switch", "-q", "-c", "feature/ABC-12-login"]);
    std::fs::write(r.join("tpl"), "Why:\n# hint\n").unwrap();
    env.git(&r, &["config", "commit.template", "tpl"]);
    let (code, v) = env.json(&["commit-help", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["issue_key"], "ABC-12");
    assert_eq!(v["data"]["prefill"], "ABC-12: ");
    assert_eq!(v["data"]["template"], "Why:");
    let (_, v) = env.json(&[
        "commit-help",
        "--type",
        "fix",
        "--summary",
        "feat: x",
        "--repo",
        repo,
    ]);
    assert_eq!(v["data"]["summary"], "fix: x");
    let (code, _) = env.json(&["commit-help", "--type", "nope", "--repo", repo]);
    assert_eq!(code, 2);
}

#[test]
fn saved_views_save_show_and_delete() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    env.git(&r, &["switch", "-q", "-c", "release/1"]);
    std::fs::write(r.join("r"), "r\n").unwrap();
    env.git(&r, &["add", "r"]);
    env.git(&r, &["commit", "-q", "-m", "on release"]);
    env.git(&r, &["switch", "-q", "main"]);
    let (code, v) = env.json(&[
        "view",
        "save",
        "releases",
        "--only",
        "refs/heads/release/*",
        "--repo",
        repo,
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = env.json(&["view", "list", "--repo", repo]);
    assert_eq!(v["data"]["views"][0]["name"], "releases");
    let (code, v) = env.json(&["view", "show", "releases", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["commits"][0]["subject"], "on release");
    let (code, _) = env.json(&["view", "delete", "releases", "--repo", repo]);
    assert_eq!(code, 0);
    let (code, _) = env.json(&["view", "show", "releases", "--repo", repo]);
    assert_eq!(code, 4);
}

#[test]
fn why_names_a_lines_commits_and_its_pull_request() {
    let env = Env::new();
    let r = env.repo("w");
    let repo = s(&r);
    std::fs::write(r.join("f"), "a\nb\n").unwrap();
    env.git(&r, &["add", "f"]);
    env.git(&r, &["commit", "-q", "-m", "first"]);
    std::fs::write(r.join("f"), "a\nB\n").unwrap();
    env.git(&r, &["commit", "-q", "-am", "Change b (#5)"]);
    let (code, v) = env.json(&["why", "f", "2", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["history"][0]["subject"], "Change b (#5)");
    assert_eq!(v["data"]["history"].as_array().unwrap().len(), 2);
    assert_eq!(v["data"]["change_request"]["number"], 5);
}

#[test]
fn a_guided_bisect_from_the_command_line() {
    let env = Env::new();
    let r = env.repo("w");
    let repo = s(&r);
    let mut ids = Vec::new();
    for i in 0..8 {
        let text = if i >= 5 { "bad" } else { "good" };
        std::fs::write(r.join("f"), format!("{text}\n{i}\n")).unwrap();
        env.git(&r, &["add", "f"]);
        env.git(&r, &["commit", "-q", "-m", &format!("c{i}")]);
        ids.push(env.git(&r, &["rev-parse", "HEAD"]).trim().to_string());
    }
    let (code, _) = env.json(&["bisect", "good", "--repo", repo]);
    assert_eq!(code, 5);
    let (code, v) = env.json(&["bisect", "start", &ids[7], &ids[0], "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert!(v["data"]["remaining"].as_u64().unwrap() > 1);
    let (code, v) = env.json(&[
        "bisect", "run", "--repo", repo, "--", "git", "grep", "--quiet", "good", "--", "f",
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["found"], ids[5].as_str());
    let (code, v) = env.json(&["bisect", "reset", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["bisecting"], false);
}

#[test]
fn sparse_checkout_and_tunes_from_the_command_line() {
    let env = Env::new();
    let r = env.repo("big");
    let repo = s(&r);
    for d in ["app", "docs"] {
        std::fs::create_dir_all(r.join(d)).unwrap();
        std::fs::write(r.join(d).join("f.txt"), d).unwrap();
    }
    env.git(&r, &["add", "."]);
    env.git(&r, &["commit", "-q", "-m", "two folders"]);
    let (code, v) = env.json(&["sparse", "status", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["enabled"], false);
    let (code, _) = env.json(&["sparse", "set", "app", "--repo", repo]);
    assert_eq!(code, 3, "changing the checkout needs --yes");
    let (code, v) = env.json(&["sparse", "set", "app", "--yes", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["state"]["dirs"][0], "app");
    assert!(!r.join("docs").join("f.txt").exists());
    let (code, v) = env.json(&["sparse", "disable", "--yes", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert!(r.join("docs").join("f.txt").exists());
    let (code, v) = env.json(&["tune", "list", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["suggestions"].as_array().unwrap().len(), 0);
    let (code, _) = env.json(&["tune", "apply", "user.name", "--repo", repo]);
    assert_eq!(code, 2);
}

#[test]
fn signing_setup_needs_yes_and_check_reads_the_signature() {
    let env = Env::new();
    let r = env.repo("signed");
    let repo = s(&r);
    std::fs::write(r.join("f"), "x").unwrap();
    env.git(&r, &["add", "f"]);
    env.git(&r, &["commit", "-q", "-m", "one"]);
    let (code, v) = env.json(&["signing", "check", "--repo", repo]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["signature"], "none");
    // A public key in a temp folder only: nothing is generated or signed.
    let key = r.parent().unwrap().join("k.pub");
    std::fs::write(&key, "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample t@x\n").unwrap();
    let (code, _) = env.json(&["signing", "setup", "--ssh", s(&key), "--repo", repo]);
    assert_eq!(code, 3);
    let (code, v) = env.json(&[
        "signing",
        "setup",
        "--ssh",
        s(&key),
        "--yes",
        "--repo",
        repo,
    ]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = env.json(&["signing", "status", "--repo", repo]);
    assert_eq!(v["data"]["sign_commits"], true);
    assert_eq!(v["data"]["format"], "ssh");
}

/// A clone behind its origin moves straight ahead.
fn pulls_a_clone_ahead(env: &Env, origin: &Path) {
    let clone = origin.with_file_name("behind");
    env.git(origin, &["clone", "-q", ".", s(&clone)]);
    env.git(origin, &["commit", "-q", "--allow-empty", "-m", "two"]);
    env.json(&["workspace", "save", "clones", s(&clone)]);
    let (code, v) = env.json(&["workspace", "pull", "clones"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["repos"][0]["commits"], 1);
    assert_eq!(v["data"]["repos"][0]["left"], serde_json::Value::Null);
}

#[test]
fn workspaces_save_status_fetch_and_remove() {
    let env = Env::new();
    let a = env.repo("wa");
    let b = env.repo("wb");
    std::fs::write(a.join("f"), "x").unwrap();
    env.git(&a, &["add", "f"]);
    env.git(&a, &["commit", "-q", "-m", "one"]);
    std::fs::write(b.join("new"), "y").unwrap();
    let (code, v) = env.json(&["workspace", "save", "team", s(&a), s(&b)]);
    assert_eq!(code, 0, "{v}");
    let (_, v) = env.json(&["workspace", "list"]);
    assert_eq!(v["data"]["workspaces"][0]["name"], "team");
    let (code, v) = env.json(&["workspace", "status", "team"]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["repos"][0]["clean"], true);
    assert_eq!(v["data"]["repos"][1]["changed"], 1);
    let (code, v) = env.json(&["workspace", "fetch", "team", "--dry-run"]);
    assert_eq!(code, 0, "{v}");
    // Neither has anything to pull from: both are left, each with its reason.
    let (code, v) = env.json(&["workspace", "pull", "team"]);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["data"]["repos"][0]["left"]["reason"], "no_upstream");
    pulls_a_clone_ahead(&env, &a);
    // Opening needs the running app.
    let (code, v) = env.json(&["workspace", "open", "team"]);
    assert_eq!(code, 7, "{v}");
    let (code, _) = env.json(&["workspace", "open", "nope"]);
    assert_eq!(code, 4);
    let (code, _) = env.json(&["workspace", "status", "nope"]);
    assert_eq!(code, 4);
    let (code, _) = env.json(&["workspace", "remove", "team"]);
    assert_eq!(code, 0);
}

#[test]
fn branches_delete_here_on_the_remote_or_both_and_worktrees_take_their_branch() {
    let env = Env::new();
    let r = env.repo_with_commit("w");
    let repo = s(&r);
    let bare = env.root.join("remote.git");
    env.git(&env.root, &["init", "-q", "--bare", "-b", "main", s(&bare)]);
    env.git(&r, &["remote", "add", "origin", s(&bare)]);
    env.git(&r, &["push", "-q", "-u", "origin", "main"]);
    // The checked-out branch is refused in plain words.
    let (code, v) = env.json(&["branch", "delete", "main", "--yes", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    assert_eq!(v["error"]["code"], "checked_out");
    // A pushed branch: only the remote copy, then here, then both for another.
    env.git(&r, &["branch", "feat"]);
    env.git(&r, &["push", "-q", "-u", "origin", "feat"]);
    let (code, v) = env.json(&[
        "branch", "delete", "feat", "--remote", "--yes", "--repo", repo,
    ]);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["data"]["where"], "remote");
    assert!(
        env.git(&bare, &["branch", "--list", "feat"])
            .trim()
            .is_empty()
    );
    assert!(!env.git(&r, &["branch", "--list", "feat"]).trim().is_empty());
    let (code, v) = env.json(&[
        "branch", "delete", "feat", "--remote", "--yes", "--repo", repo,
    ]);
    assert_eq!(code, 4, "{v}");
    env.git(&r, &["branch", "both"]);
    env.git(&r, &["push", "-q", "-u", "origin", "both"]);
    let (code, v) = env.json(&[
        "branch", "delete", "both", "--both", "--yes", "--repo", repo,
    ]);
    assert_eq!(code, 0, "{v}");
    assert!(
        env.git(&bare, &["branch", "--list", "both"])
            .trim()
            .is_empty()
    );
    assert!(env.git(&r, &["branch", "--list", "both"]).trim().is_empty());
    // Worktrees: never the main one; --delete-branch takes its branch, refusing lost commits.
    let wt = env.root.join("wt");
    env.git(&r, &["worktree", "add", "-q", "-b", "wtb", s(&wt)]);
    let (code, v) = env.json(&["worktree", "remove", repo, "--yes", "--repo", repo]);
    assert_eq!(code, 5, "{v}");
    assert_eq!(v["error"]["code"], "refused");
    std::fs::write(wt.join("n.txt"), "n\n").unwrap();
    env.git(&wt, &["add", "n.txt"]);
    env.git(&wt, &["commit", "-q", "-m", "only on wtb"]);
    let (code, v) = env.json(&[
        "worktree",
        "remove",
        s(&wt),
        "--delete-branch",
        "--yes",
        "--repo",
        repo,
    ]);
    assert_eq!(code, 5, "{v}");
    assert_eq!(v["error"]["code"], "unmerged");
    assert!(wt.exists());
    let (code, v) = env.json(&[
        "worktree",
        "remove",
        s(&wt),
        "--delete-branch",
        "--force",
        "--yes",
        "--repo",
        repo,
    ]);
    assert_eq!(code, 0, "{v}");
    assert!(!wt.exists());
    assert!(env.git(&r, &["branch", "--list", "wtb"]).trim().is_empty());
}

/// Runs with `--json` and `input` on standard input.
fn json_with_input(env: &Env, args: &[&str], input: &str) -> (i32, String) {
    use std::io::Write;
    let mut child = env
        .cmd(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let text = [out.stdout, out.stderr].concat();
    (out.status.code().unwrap(), String::from_utf8(text).unwrap())
}

#[test]
fn a_git_login_is_saved_and_forgotten_without_showing_it() {
    let env = Env::new();
    let dir = env.repo_with_commit("r");
    env.git(
        &dir,
        &["remote", "add", "origin", "https://127.0.0.1:1/a/b.git"],
    );
    let repo = dir.to_str().unwrap();
    let save = ["--json", "account", "git-save", "me", "--repo", repo];
    let (code, text) = json_with_input(&env, &save, "made-up-secret\n");
    assert_ne!(code, 0);
    assert!(text.contains("no_credential_helper"), "{text}");

    let kept = env.root.join("kept");
    let helper = format!("store --file={}", kept.to_str().unwrap().replace('\\', "/"));
    env.git(&dir, &["config", "credential.helper", &helper]);
    let (code, text) = json_with_input(&env, &save, "made-up-secret\n");
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("made-up"), "{text}");
    let file = std::fs::read_to_string(&kept).unwrap();
    assert!(file.contains("me:made-up-secret@"), "{file}");

    let (_, v) = env.json(&["account", "git-status", "--repo", repo]);
    assert_eq!(v["data"]["name"], "me");
    assert_eq!(v["data"]["keeper"], "plain-file");
    let (code, _) = env.json(&["account", "git-forget", "--repo", repo]);
    assert_ne!(code, 0, "it asks for --yes");
    let (code, _) = env.json(&["account", "git-forget", "--yes", "--repo", repo]);
    assert_eq!(code, 0);
    let file = std::fs::read_to_string(&kept).unwrap();
    assert!(!file.contains("made-up"));
}

/// The tests' data folder is throwaway, so the system's real password store is never touched
/// and the key has nowhere to go: that is said before anything is sent.
#[test]
fn an_ai_key_with_nowhere_to_keep_it_is_refused_and_never_shown() {
    let env = Env::new();
    let (code, text) = json_with_input(&env, &["--json", "ai", "key-set"], "sk-made-up\n");
    assert_ne!(code, 0);
    assert!(text.contains("no_key_store"), "{text}");
    assert!(!text.contains("sk-made-up"), "{text}");
    let unknown = ["--json", "ai", "key-set", "--model", "nope"];
    let (_, text) = json_with_input(&env, &unknown, "sk-made-up\n");
    assert!(text.contains("claude-opus-5-6"), "{text}");
    let (code, _) = env.json(&["ai", "key-remove"]);
    assert_ne!(code, 0, "it asks for --yes");
    let (code, _) = env.json(&["ai", "key-remove", "--yes"]);
    assert_eq!(code, 0);
}
