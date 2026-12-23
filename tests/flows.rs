//! `git-eze-cli flow` as built, with throwaway settings folders and a temp repository.

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

struct Bed {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Bed {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let plain = root.to_str().and_then(|r| r.strip_prefix(r"\\?\"));
        let root = plain.map_or(root.clone(), PathBuf::from);
        let bed = Self { _dir: dir, root };
        for d in ["config", "work/.git-eze"] {
            std::fs::create_dir_all(bed.root.join(d)).unwrap();
        }
        bed.git(&["init", "-q", "-b", "main"]);
        bed.git(&["commit", "-q", "--allow-empty", "-m", "one"]);
        bed
    }

    fn fenced(&self, program: &str, args: &[&str]) -> Command {
        let mut c = Command::new(program);
        c.args(args)
            .current_dir(self.root.join("work"))
            .env("GIT_EZE_CONFIG_DIR", self.root.join("config"))
            .env("GIT_EZE_CACHE_DIR", self.root.join("cache"))
            .env("GIT_EZE_DATA_DIR", self.root.join("data"))
            .env_remove("GIT_EZE_REPO")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.root.join("no-global"))
            .env("GIT_CEILING_DIRECTORIES", &self.root);
        for who in ["AUTHOR", "COMMITTER"] {
            c.env(format!("GIT_{who}_NAME"), "Test")
                .env(format!("GIT_{who}_EMAIL"), "test@example.com");
        }
        c
    }

    fn git(&self, args: &[&str]) -> String {
        let out = self.fenced("git", args).output().unwrap();
        assert!(out.status.success(), "git {args:?}");
        String::from_utf8(out.stdout).unwrap()
    }

    /// Runs `flow <args>` with `--json`: the exit code and the envelope.
    fn flow(&self, args: &[&str]) -> (i32, Value) {
        let all: Vec<&str> = ["--json", "flow"].iter().chain(args).copied().collect();
        let program = env!("CARGO_BIN_EXE_git-eze-cli");
        let out = self.fenced(program, &all).output().unwrap();
        let answer = serde_json::from_slice(&out.stdout).unwrap();
        (out.status.code().unwrap(), answer)
    }

    fn write(&self, file: &str, steps: &str) {
        let text = format!("version = 1\n[[flow]]\nname = \"Release\"\n{steps}");
        std::fs::write(self.root.join(file), text).unwrap();
    }
}

const MINE: &str = "config/flows.toml";
const SHARED: &str = "work/.git-eze/flows.toml";
const TAG: &str = "[[flow.step]]\ndo = \"tag\"\nname = \"v{version}\"\n";

#[test]
fn a_flow_is_listed_planned_and_run_only_with_yes() {
    let bed = Bed::new();
    assert_eq!(
        bed.flow(&["list"]).1["data"]["flows"],
        serde_json::json!([])
    );
    bed.write(MINE, &format!("{TAG}[[flow.step]]\ndo = \"push\"\n"));
    let (_, shown) = bed.flow(&["show", "release"]);
    assert_eq!(shown["data"]["asks"][0], "version");

    let (code, no_value) = bed.flow(&["run", "Release", "--yes"]);
    assert_eq!((code, &no_value["error"]["code"]), (2, &"usage".into()));
    let run = ["run", "Release", "--value", "version=1.0"];
    // There is no server: the push is known to fail before the tag is made.
    let with_yes = [&run[..], &["--yes"]].concat();
    let (code, e) = bed.flow(&with_yes);
    assert_eq!((code, &e["error"]["code"]), (5, &"cannot_run".into()));
    assert_eq!(bed.git(&["tag"]), "");

    bed.git(&["remote", "add", "origin", "../nowhere"]);
    let (code, asks) = bed.flow(&run);
    assert_eq!(code, 3);
    assert_eq!(asks["data"]["steps"][0]["command"], "git tag v1.0");
    let dry = [&run[..], &["--dry-run"]].concat();
    assert_eq!(bed.flow(&dry).0, 0);
    assert_eq!(bed.git(&["tag"]), "", "nothing ran yet");
    let (code, end) = bed.flow(&with_yes);
    assert_eq!(code, 1);
    assert_eq!(end["data"]["states"], serde_json::json!(["done", "failed"]));
    assert_eq!(bed.git(&["tag"]), "v1.0\n");
}

#[test]
fn a_repositorys_flow_runs_only_as_the_plan_that_was_looked_at() {
    let bed = Bed::new();
    bed.write(SHARED, TAG);
    let value = ["--value", "version=2"];
    let plan = |bed: &Bed| {
        let (code, p) = bed.flow(&[&["plan", "Release"], &value[..]].concat());
        assert_eq!(code, 0);
        p["data"]["plan"].as_str().unwrap().to_string()
    };
    let run = |bed: &Bed, id: &str| {
        let id = ["--plan", id];
        let id = if id[1].is_empty() { &id[..0] } else { &id[..] };
        let (code, e) = bed.flow(&[&["run", "Release", "--yes"], &value[..], id].concat());
        (code, e["error"]["code"].clone())
    };
    assert_eq!(run(&bed, ""), (5, "plan_changed".into()));
    let old = plan(&bed);
    bed.write(SHARED, &TAG.replace("v{", "other-{"));
    assert_eq!(run(&bed, &old), (5, "plan_changed".into()));
    assert_eq!(bed.git(&["tag"]), "");
    let now = plan(&bed);
    assert_eq!(run(&bed, &now).0, 0);
    assert_eq!(bed.git(&["tag"]), "other-2\n");

    bed.write(
        SHARED,
        "[[flow.step]]\ndo = \"command\"\nrun = [\"calc\"]\n",
    );
    let (code, e) = bed.flow(&["plan", "Release"]);
    assert_eq!((code, &e["error"]["code"]), (5, &"bad_flow_file".into()));
    let (code, all) = bed.flow(&["list"]);
    assert_eq!(
        (code, &all["data"]["problems"][0]["from"]),
        (0, &"repository".into())
    );
}
