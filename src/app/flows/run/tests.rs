use std::path::Path;

use super::*;
use crate::app::flows::file::REPO_FILE;
use crate::app::flows::{Flow, Owner, Step, file};
use crate::git::Wait as _;
use crate::git::branch_ops::PullMode;
use crate::git::repo::testutil::{git, init, user_repo};

/// A repository on `main` with a pushed `develop` one commit ahead, and a bare server.
struct Bed {
    tmp: tempfile::TempDir,
    repo: Repo,
}

impl Bed {
    fn new() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, server) = (tmp.path().join("work"), tmp.path().join("server"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&server).unwrap();
        init(&dir);
        git(&server, &["init", "-q", "--bare", "-b", "main"]);
        git(&dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
        git(&dir, &["remote", "add", "origin", "../server"]);
        git(&dir, &["push", "-q", "-u", "origin", "main"]);
        git(&dir, &["switch", "-q", "-c", "develop"]);
        std::fs::write(dir.join("f.txt"), "new\n").unwrap();
        git(&dir, &["add", "f.txt"]);
        git(&dir, &["commit", "-q", "-m", "two"]);
        git(&dir, &["push", "-q", "-u", "origin", "develop"]);
        let repo = user_repo(&dir);
        Self { tmp, repo }
    }

    fn own(&self) -> std::path::PathBuf {
        self.tmp.path().join("config/flows.toml")
    }

    fn server(&self, args: &[&str]) -> String {
        git(&self.tmp.path().join("server"), args)
    }

    fn save(&self, steps: Vec<Step>) {
        let flow = Flow {
            name: "Release".into(),
            steps,
        };
        let read = file::load_own(&self.own()).unwrap();
        file::save_own(&self.own(), &[flow], &read).unwrap();
    }

    fn ran(&self) -> Vec<String> {
        let log = self.repo.git.log.snapshot();
        let own = log.iter().filter(|e| !e.background);
        own.map(|e| e.display.clone()).collect()
    }
}

fn place<'a>(repo: &'a Repo, own: &'a Path) -> Place<'a> {
    Place {
        repo,
        own: Some(own),
        forge: None,
        pull_mode: PullMode::default(),
    }
}

fn asked(owner: Owner, version: &str) -> Asked {
    let values = match version {
        "" => vec![],
        v => vec![("version".into(), v.into())],
    };
    Asked {
        owner,
        name: "Release".into(),
        values,
    }
}

fn release() -> Vec<Step> {
    vec![
        Step::Fetch,
        Step::Switch {
            branch: "main".into(),
        },
        Step::Pull,
        Step::Merge {
            branch: "develop".into(),
        },
        Step::Push,
        Step::Tag {
            name: "v{version}".into(),
            message: "Version {version}".into(),
        },
        Step::PushTag {
            name: "v{version}".into(),
        },
    ]
}

/// A program that writes to stdout and ends with `code`.
fn program(dir: &Path, code: i32) -> String {
    let file = dir.join(if cfg!(windows) { "tool.cmd" } else { "tool" });
    let text = match cfg!(windows) {
        true => format!("@echo off\r\necho said %1\r\necho ran> ran.txt\r\nexit /b {code}\r\n"),
        false => format!("#!/bin/sh\necho \"said $1\"\necho ran > ran.txt\nexit {code}\n"),
    };
    std::fs::write(&file, text).unwrap();
    #[cfg(unix)]
    crate::git::repo::testutil::make_executable(&file);
    file.to_string_lossy().into_owned()
}

#[test]
fn a_release_runs_from_fetch_to_pushed_tag() {
    let bed = Bed::new();
    bed.save(release());
    let own = bed.own();
    let (place, asked) = (place(&bed.repo, &own), asked(Owner::Mine, "1.2"));
    let plan = place.plan(&asked).wait().unwrap();
    assert_eq!(bed.ran(), [""; 0], "planning only reads");
    let end = start(place, &asked, &plan, &Watch::default())
        .wait()
        .unwrap();
    assert!(end.finished() && end.failed.is_none(), "{end:?}");
    assert_eq!(bed.server(&["log", "-1", "--format=%s", "v1.2"]), "two\n");
    assert_eq!(bed.server(&["log", "-1", "--format=%s", "main"]), "two\n");
    assert_eq!(bed.server(&["cat-file", "-t", "v1.2"]), "tag\n");
    let ran = bed.ran();
    assert!(!ran.iter().any(|c| c.contains("force")), "{ran:?}");
    let backups = git(&bed.repo.root, &["for-each-ref", "refs/git-eze/backup"]);
    assert!(backups.contains("merge"), "the merge kept its backup");
}

#[test]
fn it_stops_at_the_first_failure_and_says_what_did_not_run() {
    let bed = Bed::new();
    let tool = program(bed.tmp.path(), 3);
    let mut steps = release();
    steps.insert(
        2,
        Step::Command {
            run: vec![tool, "{version}".into()],
        },
    );
    bed.save(steps);
    let own = bed.own();
    let (place, asked) = (place(&bed.repo, &own), asked(Owner::Mine, "1.2"));
    let plan = place.plan(&asked).wait().unwrap();
    let end = start(place, &asked, &plan, &Watch::default())
        .wait()
        .unwrap();
    assert_eq!((end.done, end.stopped, end.conflicts), (2, false, false));
    let why = end.failed.unwrap().to_string();
    assert!(why.contains("said 1.2"), "its own output: {why}");
    assert!(
        bed.repo.root.join("ran.txt").exists(),
        "ran in the repository"
    );
    assert_eq!(bed.server(&["tag"]), "");
}

#[test]
fn a_changed_flow_or_repository_is_looked_at_again() {
    let bed = Bed::new();
    let shared = Flow {
        name: "Release".into(),
        steps: vec![Step::Push],
    };
    let write = |f: &Flow| {
        let s = file::sharing(&bed.repo.root, f).unwrap();
        file::share(&bed.repo.root, &s).unwrap();
    };
    write(&shared);
    let own = bed.own();
    let (place, asked) = (place(&bed.repo, &own), asked(Owner::Repository, ""));
    let go = |plan: &Plan| start(place, &asked, plan, &Watch::default()).wait();
    let plan = place.plan(&asked).wait().unwrap();

    // The same steps written differently are still a file nobody has looked at.
    let path = bed.repo.root.join(REPO_FILE);
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}# x\n")).unwrap();
    let Err(NotStarted::Changed(now)) = go(&plan) else {
        panic!("ran a changed file");
    };
    // Another branch is checked out: the push would go elsewhere.
    git(&bed.repo.root, &["switch", "-q", "main"]);
    assert!(matches!(go(&now), Err(NotStarted::Changed(_))));
    // A command put into it is refused before it is planned.
    std::fs::write(
        &path,
        text.replace("\"push\"", "\"command\"\nrun = [\"x\"]"),
    )
    .unwrap();
    assert!(matches!(
        go(&now),
        Err(NotStarted::Plan(PlanError::File(_)))
    ));
    assert_eq!(bed.ran(), [""; 0], "nothing ran");
}

/// A program step may change where the next push would go: it then goes nowhere.
#[test]
fn a_push_moved_by_an_earlier_step_is_not_made() {
    let bed = Bed::new();
    for args in [
        &["branch", "--set-upstream-to=origin/main"][..],
        &["switch", "-q", "main"],
    ] {
        let mut run = vec!["git".to_string()];
        run.extend(args.iter().map(|a| a.to_string()));
        bed.save(vec![Step::Command { run }, Step::Push]);
        let own = bed.own();
        let (place, asked) = (place(&bed.repo, &own), asked(Owner::Mine, ""));
        let plan = place.plan(&asked).wait().unwrap();
        let end = start(place, &asked, &plan, &Watch::default())
            .wait()
            .unwrap();
        assert_eq!(end.done, 1);
        let why = end.failed.unwrap().to_string();
        assert!(
            why.contains("not the one this flow was confirmed for"),
            "{why}"
        );
        git(&bed.repo.root, &["switch", "-q", "develop"]);
        git(
            &bed.repo.root,
            &["branch", "-q", "--set-upstream-to=origin/develop"],
        );
    }
    assert_eq!(bed.server(&["log", "-1", "--format=%s", "main"]), "one\n");
}

#[test]
fn it_can_be_stopped_and_waits_for_a_paused_merge() {
    let bed = Bed::new();
    bed.save(release());
    let own = bed.own();
    let (place, asked) = (place(&bed.repo, &own), asked(Owner::Mine, "1"));
    let plan = place.plan(&asked).wait().unwrap();
    let watch = Watch::default();
    watch.progress.cancel();
    let end = start(place, &asked, &plan, &watch).wait().unwrap();
    assert_eq!((end.done, end.stopped, end.finished()), (0, true, false));
    std::fs::write(bed.repo.root.join(".git/MERGE_HEAD"), "x").unwrap();
    let end = start(place, &asked, &plan, &Watch::default()).wait();
    assert!(matches!(end, Err(NotStarted::Busy)));
    assert_eq!(bed.ran(), [""; 0]);
}

#[test]
fn uncommitted_changes_and_conflicts_stop_it_with_nothing_lost() {
    let bed = Bed::new();
    let root = &bed.repo.root;
    bed.save(release());
    let own = bed.own();
    let (place, asked) = (place(&bed.repo, &own), asked(Owner::Mine, "1"));
    // Switching away would lose this edit.
    std::fs::write(root.join("f.txt"), "edited\n").unwrap();
    let go = || {
        let plan = place.plan(&asked).wait().unwrap();
        start(place, &asked, &plan, &Watch::default())
            .wait()
            .unwrap()
    };
    let end = go();
    assert_eq!(end.done, 1);
    assert!(
        end.failed
            .unwrap()
            .to_string()
            .contains("uncommitted changes")
    );
    assert_eq!(
        std::fs::read_to_string(root.join("f.txt")).unwrap(),
        "edited\n"
    );
    git(root, &["checkout", "-q", "--", "f.txt"]);

    git(root, &["switch", "-q", "main"]);
    std::fs::write(root.join("f.txt"), "other\n").unwrap();
    git(root, &["add", "f.txt"]);
    git(root, &["commit", "-q", "-m", "clash"]);
    let end = go();
    assert_eq!((end.done, end.conflicts), (3, true));
    assert_eq!(bed.server(&["tag"]), "");
}
