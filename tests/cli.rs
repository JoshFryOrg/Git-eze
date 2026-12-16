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
        let root = dir.path().canonicalize().unwrap();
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
        c
    }

    fn run(&self, args: &[&str]) -> Output {
        self.cmd(args).output().unwrap()
    }

    /// Runs with `--json` and returns (exit code, envelope).
    fn json(&self, args: &[&str]) -> (i32, Value) {
        let mut all = args.to_vec();
        all.push("--json");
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
