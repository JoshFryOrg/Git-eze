use super::*;
use crate::git::Wait;
use crate::git::refs::RefKind;
use crate::git::repo::testutil::{git, init, user_repo};

#[test]
fn remote_config_parses_names_urls_and_rewrites() {
    let out = b"remote.origin.url\nhttps://github.com/a/b.git\0remote.origin.fetch\n+refs/heads/*:refs/remotes/origin/*\0remote.my.fork.pushurl\ngh:me/b\0url.https://github.com/.insteadof\ngh:\0url.https://github.com/org/.insteadof\ngh:org/\0";
    let c = RemoteConfig::parse(out);
    assert_eq!(c.names, ["origin", "my.fork"]);
    assert_eq!(
        c.urls,
        [("origin".into(), "https://github.com/a/b.git".into())]
    );
    assert_eq!(c.rewrite("gh:me/x"), "https://github.com/me/x");
    assert_eq!(
        c.rewrite("gh:org/x"),
        "https://github.com/org/x",
        "longest prefix"
    );
    assert_eq!(c.rewrite("ssh://h/x"), "ssh://h/x");
    assert_eq!(c.url("my.fork"), None);
    assert_eq!(RemoteConfig::parse(b""), RemoteConfig::default());
}

#[test]
fn remote_config_agrees_with_git_remote_and_get_url() {
    let tmp = tempfile::tempdir().unwrap();
    init(tmp.path());
    let repo = user_repo(tmp.path());
    assert_eq!(
        repo.remote_config().wait().unwrap(),
        RemoteConfig::default()
    );
    git(tmp.path(), &["remote", "add", "origin", "gh:a/b"]);
    git(
        tmp.path(),
        &["remote", "add", "up.stream", "https://example.invalid/x"],
    );
    git(
        tmp.path(),
        &["config", "url.https://github.com/.insteadOf", "gh:"],
    );
    let c = repo.remote_config().wait().unwrap();
    assert_eq!(c.names, repo.remotes().wait().unwrap());
    for name in ["origin", "up.stream"] {
        assert_eq!(
            c.url(name).unwrap(),
            git(tmp.path(), &["remote", "get-url", name]).trim()
        );
    }
}

#[test]
fn a_remote_branch_double_click_follows_how_the_local_branch_stands() {
    assert_eq!(RemoteCheckout::from_counts("0\t0\n"), RemoteCheckout::Same);
    assert_eq!(
        RemoteCheckout::from_counts("0\t3\n"),
        RemoteCheckout::FastForward
    );
    assert_eq!(
        RemoteCheckout::from_counts("2\t1\n"),
        RemoteCheckout::Diverged {
            ahead: 2,
            behind: 1
        }
    );
    let tmp = tempfile::tempdir().unwrap();
    init(tmp.path());
    commit(tmp.path(), "f", "one");
    let repo = user_repo(tmp.path());
    git(
        &repo.root,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    assert_eq!(
        repo.remote_checkout_plan("origin/main", "main")
            .wait()
            .unwrap(),
        RemoteCheckout::Same
    );
    assert_eq!(
        repo.remote_checkout_plan("origin/main", "fresh")
            .wait()
            .unwrap(),
        RemoteCheckout::Create
    );
    commit(&repo.root, "n", "local");
    assert!(matches!(
        repo.remote_checkout_plan("origin/main", "main")
            .wait()
            .unwrap(),
        RemoteCheckout::Diverged { ahead: 1, .. }
    ));
    repo.reset_branch_to_remote("origin/main", "main")
        .wait()
        .unwrap();
    assert_eq!(
        repo.remote_checkout_plan("origin/main", "main")
            .wait()
            .unwrap(),
        RemoteCheckout::Same
    );
    assert!(!repo.backups().wait().unwrap().is_empty(), "a backup first");
}

#[test]
fn a_new_repository_starts_on_the_chosen_branch_and_can_commit_its_files() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("fresh");
    let log = CommandLog::default();
    let g = Path::new("git");
    assert!(
        init_repo(g, &dir, "-x", &log).wait().is_err(),
        "no option for a name"
    );
    // A temp folder inside a repository (a home folder kept in git) that does not ignore it
    // must be refused, folder missing or not; the rest needs a temp folder outside any
    // repository, or one the enclosing repository ignores.
    let outer = std::process::Command::new("git")
        .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(tmp.path())
        .output()
        .unwrap();
    let outer_ignores = std::process::Command::new("git")
        .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
        .args(["check-ignore", "-q", "--"])
        .arg(&dir)
        .current_dir(tmp.path())
        .status()
        .unwrap()
        .success();
    if outer.status.success() && !outer_ignores {
        assert!(init_repo(g, &dir, "trunk", &log).wait().is_err());
        assert!(!dir.exists());
        return;
    }
    init_repo(g, &dir, "trunk", &log).wait().unwrap();
    assert!(!has_files(&dir), "only .git so far");
    assert_eq!(
        git(&dir, &["symbolic-ref", "--short", "HEAD"]).trim(),
        "trunk"
    );
    git(&dir, &["config", "user.name", "T"]);
    git(&dir, &["config", "user.email", "t@example.com"]);
    let started = tmp.path().join("started");
    init_repo(g, &started, "main", &log).wait().unwrap();
    git(&started, &["config", "user.name", "T"]);
    git(&started, &["config", "user.email", "t@example.com"]);
    let readme = start_with_readme(g, &started, "Initial commit", &log);
    readme.wait().unwrap();
    assert_eq!(git(&started, &["show", "HEAD:README.md"]), "# started\n");
    assert_eq!(
        git(&started, &["log", "--format=%s"]).trim(),
        "Initial commit"
    );
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    assert!(has_files(&dir));
    first_commit(g, &dir, "Initial commit", &log)
        .wait()
        .unwrap();
    assert_eq!(git(&dir, &["log", "--format=%s"]).trim(), "Initial commit");
    assert!(!default_initial_branch(g, &log).wait().is_empty());
    let inner = dir.join("inner");
    std::fs::create_dir_all(&inner).unwrap();
    assert!(
        init_repo(g, &inner, "main", &log).wait().is_err(),
        "never a repository inside another"
    );
    assert!(!inner.join(".git").exists());
    let missing = dir.join("not-yet").join("deeper");
    assert!(
        init_repo(g, &missing, "main", &log).wait().is_err(),
        "a folder still to be made inside a repository is refused too"
    );
    assert!(!missing.exists());
    // A folder the enclosing repository ignores is allowed, existing or not.
    std::fs::write(dir.join(".gitignore"), "vendor/\nscratch/\n").unwrap();
    let ignored = dir.join("vendor");
    std::fs::create_dir_all(&ignored).unwrap();
    init_repo(g, &ignored, "main", &log).wait().unwrap();
    assert!(ignored.join(".git").exists());
    let ignored_missing = dir.join("scratch").join("tool");
    init_repo(g, &ignored_missing, "main", &log).wait().unwrap();
    assert!(ignored_missing.join(".git").exists());
    let not_ignored = dir.join("src");
    assert!(init_repo(g, &not_ignored, "main", &log).wait().is_err());
    assert!(!not_ignored.exists());
}

#[test]
fn clone_target_adds_the_name_only_inside_a_busy_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let empty = tmp.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    std::fs::write(tmp.path().join("x.txt"), "x").unwrap();
    let url = "https://github.com/o/tool.git";
    assert_eq!(clone_target(url, tmp.path()), tmp.path().join("tool"));
    assert_eq!(clone_target(url, &empty), empty);
    assert_eq!(
        clone_target(url, &tmp.path().join("new")),
        tmp.path().join("new")
    );
    assert_eq!(clone_target("", tmp.path()), tmp.path());
}

fn commit(dir: &Path, file: &str, text: &str) {
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", text]);
}

/// A work repo with one commit on `main`, pushed to a bare `remote.git` as `origin`.
fn with_remote(tmp: &Path) -> (std::path::PathBuf, std::path::PathBuf, Repo) {
    let dir = tmp.join("work");
    let remote = tmp.join("remote.git");
    std::fs::create_dir(&dir).unwrap();
    init(&dir);
    git(tmp, &["init", "-q", "--bare", "-b", "main", "remote.git"]);
    commit(&dir, "f", "one");
    git(&dir, &["remote", "add", "origin", remote.to_str().unwrap()]);
    let repo = user_repo(&dir);
    repo.push_branch(false, false, &Progress::default())
        .unwrap();
    (dir, remote, repo)
}

/// The Worktrees view's Remove, end to end: the same calls the view and the right-click menu
/// make (`remove_refusal`, `remove_worktree`, then the offered branch delete through
/// `delete_plan` and `delete_branch_in`), once per way of deleting the branch.
#[test]
fn removing_a_worktree_then_its_branch_local_remote_or_both() {
    for which in [DeleteWhere::Local, DeleteWhere::Remote, DeleteWhere::Both] {
        let tmp = tempfile::tempdir().unwrap();
        let (dir, remote, repo) = with_remote(tmp.path());
        let wt = tmp.path().join("wt-feat");
        git(&dir, &["branch", "feat"]);
        git(&dir, &["push", "-q", "-u", "origin", "feat"]);
        git(
            &dir,
            &["worktree", "add", "-q", wt.to_str().unwrap(), "feat"],
        );
        assert_eq!(repo.worktrees().wait().unwrap().len(), 2);
        // The main worktree and the one open here are refused.
        assert!(repo.remove_refusal(&dir).wait().unwrap().is_some());
        assert!(repo.remove_worktree(&dir, true).wait().is_err());
        let other = user_repo(&wt);
        assert!(other.remove_refusal(&wt).wait().unwrap().is_some());
        assert!(other.remove_worktree(&wt, true).wait().is_err());
        assert!(wt.exists());

        assert!(repo.remove_refusal(&wt).wait().unwrap().is_none());
        repo.remove_worktree(&wt, false).wait().unwrap();
        assert!(!wt.exists(), "{which:?}: the folder is gone");
        let list = repo.worktrees().wait().unwrap();
        assert_eq!(list.len(), 1, "{which:?}: git worktree list drops it");
        assert!(
            !git(&dir, &["worktree", "list", "--porcelain"]).contains("wt-feat"),
            "{which:?}"
        );

        let plan = repo.delete_plan("feat", None).wait().unwrap();
        assert!(plan.local && plan.remote.is_some() && !plan.checked_out);
        repo.delete_branch_in(&plan, which, true, &Progress::default())
            .wait()
            .unwrap();
        let local = git(&dir, &["branch", "--list", "feat"]);
        let on_remote = git(&remote, &["branch", "--list", "feat"]);
        assert_eq!(local.trim().is_empty(), which.local(), "{which:?} local");
        assert_eq!(
            on_remote.trim().is_empty(),
            which.remote(),
            "{which:?} remote"
        );
    }
}

/// Publish with an address: a repo with no remote gets `origin`, and the first push sets
/// the upstream by itself.
#[test]
fn add_remote_then_push_sets_the_upstream() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("work");
    std::fs::create_dir(&dir).unwrap();
    init(&dir);
    git(
        tmp.path(),
        &["init", "-q", "--bare", "-b", "main", "remote.git"],
    );
    commit(&dir, "f", "one");
    let repo = user_repo(&dir);
    let err = repo
        .push_branch(false, false, &Progress::default())
        .unwrap_err();
    assert_eq!(
        crate::git::problem::classify(&err.to_string()),
        Some(crate::git::problem::Problem::NoRemote)
    );
    let url = tmp.path().join("remote.git");
    repo.add_remote("origin", url.to_str().unwrap())
        .wait()
        .unwrap();
    assert_eq!(repo.remotes().wait().unwrap(), vec!["origin".to_string()]);
    repo.push_branch(false, false, &Progress::default())
        .unwrap();
    let up = git(&dir, &["rev-parse", "--abbrev-ref", "main@{upstream}"]);
    assert_eq!(up.trim(), "origin/main");
    let again = repo
        .add_remote("origin", url.to_str().unwrap())
        .wait()
        .unwrap_err();
    assert_eq!(
        crate::git::problem::classify(&again.to_string()),
        Some(crate::git::problem::Problem::RemoteExists)
    );
}

#[test]
fn integration_switches_the_named_branch_and_preserves_dirty_work() {
    let tmp = tempfile::tempdir().unwrap();
    init(tmp.path());
    commit(tmp.path(), "base", "base");
    let repo = user_repo(tmp.path());
    repo.create_branch("a", "HEAD", true).wait().unwrap();
    commit(tmp.path(), "a", "a");
    repo.create_branch("b", "main", false).wait().unwrap();
    repo.checkout_branch("main").wait().unwrap();
    let before = git(tmp.path(), &["rev-parse", "main"]);
    let preview = repo
        .preview(&crate::git::preview::Risky::MergeInto {
            branch: "b".into(),
            from: "a".into(),
        })
        .wait()
        .unwrap();
    assert_eq!(preview.moved.len(), 1);
    assert_eq!(
        repo.status().wait().unwrap().branch.head.as_deref(),
        Some("main")
    );
    std::fs::write(tmp.path().join("untracked"), "keep me").unwrap();
    assert!(repo.checkout_and_merge("b", "a").wait().is_err());
    assert_eq!(
        repo.status().wait().unwrap().branch.head.as_deref(),
        Some("main")
    );
    // Adopt the untracked file as user work before retrying.
    git(tmp.path(), &["add", "untracked"]);
    git(tmp.path(), &["commit", "-qm", "keep work"]);
    repo.checkout_and_merge("b", "a").wait().unwrap();
    assert_eq!(
        repo.status().wait().unwrap().branch.head.as_deref(),
        Some("b")
    );
    assert_eq!(
        git(tmp.path(), &["rev-parse", "b"]),
        git(tmp.path(), &["rev-parse", "a"])
    );
    assert_ne!(git(tmp.path(), &["rev-parse", "main"]), before);
    let main = git(tmp.path(), &["rev-parse", "main"]);
    repo.checkout_and_rebase("a", "main").wait().unwrap();
    assert_eq!(
        repo.status().wait().unwrap().branch.head.as_deref(),
        Some("a")
    );
    assert_eq!(git(tmp.path(), &["rev-parse", "main"]), main);
    assert!(repo.checkout_and_merge("missing", "a").wait().is_err());
}

#[test]
fn pure_helpers() {
    assert_eq!(PullMode::default(), PullMode::FfIfPossible);
    assert_eq!(
        toml::to_string(&crate::app::settings::Settings {
            pull_mode: PullMode::FfOnly,
            ..Default::default()
        })
        .unwrap()
        .lines()
        .find(|l| l.starts_with("pull_mode")),
        Some("pull_mode = \"ff-only\"")
    );
    assert_eq!(
        clone_folder_name("https://github.com/a/b.git").as_deref(),
        Some("b")
    );
    assert_eq!(clone_folder_name("git@host:a/c").as_deref(), Some("c"));
    assert_eq!(clone_folder_name("C:\\src\\d\\").as_deref(), Some("d"));
    assert_eq!(clone_folder_name(""), None);
    assert_eq!(
        parse_remote_urls(
            b"remote.origin.url\nhttps://github.com/a/b.git\0remote.my.fork.url\ngit@x:y\0"
        ),
        vec![
            (
                "origin".to_string(),
                "https://github.com/a/b.git".to_string()
            ),
            ("my.fork".to_string(), "git@x:y".to_string())
        ]
    );
}

#[test]
fn creates_renames_checks_out_and_deletes_branches() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("work");
    std::fs::create_dir(&dir).unwrap();
    init(&dir);
    commit(&dir, "f", "one");
    let repo = user_repo(&dir);
    assert!(repo.create_branch("-x", "HEAD", false).wait().is_err());
    assert!(
        repo.create_branch("bad..name", "HEAD", false)
            .wait()
            .is_err()
    );
    repo.create_branch("feat", "HEAD", false).wait().unwrap();
    repo.rename_branch("feat", "feature").wait().unwrap();
    repo.checkout_branch("feature").wait().unwrap();
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "feature");
    commit(&dir, "g", "two");
    repo.checkout_branch("main").wait().unwrap();

    // Unmerged: refused without force, with an error the UI recognises.
    let err = repo.delete_branch("feature", false).wait().unwrap_err();
    assert!(is_unmerged_error(&err), "{err}");
    repo.delete_branch("feature", true).wait().unwrap();
    assert!(!repo.branch_exists("feature").wait());

    // Create-and-switch at a commit, then a detached checkout.
    let first = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    repo.create_branch("here", &first, true).wait().unwrap();
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "here");
    repo.checkout_detached(&first).wait().unwrap();
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "");
    // A merged branch deletes without force.
    repo.delete_branch("here", false).wait().unwrap();
}

#[test]
fn parses_lost_commits_and_offers_the_places_that_exist() {
    let out = b"abc1234\x1ffeat: one\x1e\ndef5678\x1ffix: two words\x1e\n";
    assert_eq!(
        parse_lost(out),
        vec![
            LostCommit {
                id: "abc1234".into(),
                summary: "feat: one".into()
            },
            LostCommit {
                id: "def5678".into(),
                summary: "fix: two words".into()
            },
        ]
    );
    assert!(parse_lost(b"").is_empty());
    assert_eq!(
        DeleteWhere::default_for(true, true),
        Some(DeleteWhere::Local)
    );
    assert_eq!(
        DeleteWhere::default_for(false, true),
        Some(DeleteWhere::Remote)
    );
    assert_eq!(DeleteWhere::default_for(false, false), None);
    assert_eq!(DeleteWhere::choices(true, true).len(), 3);
    assert_eq!(DeleteWhere::choices(false, true), vec![DeleteWhere::Remote]);
    let plan = DeletePlan {
        name: "x".into(),
        local: true,
        checked_out: false,
        remote: Some(("origin".into(), "x".into())),
    };
    let a = lost_args(&plan, DeleteWhere::Both).unwrap();
    assert!(a.contains(&"refs/heads/x".to_string()));
    assert!(a.contains(&"--exclude=refs/remotes/origin/x".to_string()));
    assert_eq!(a.last().map(String::as_str), Some("--"));
    let local_only = DeletePlan {
        remote: None,
        ..plan
    };
    assert!(lost_args(&local_only, DeleteWhere::Remote).is_none());
}

/// Delete a branch here, on the remote, or both, against a bare remote.
#[test]
fn deletes_a_branch_locally_remotely_or_both() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, remote, repo) = with_remote(tmp.path());
    let p = Progress::default();
    let on_remote = |b: &str| !git(&remote, &["branch", "--list", b]).trim().is_empty();

    // The checked-out branch is refused, in plain words, and left alone.
    let plan = repo.delete_plan("main", None).wait().unwrap();
    assert!(plan.checked_out);
    assert_eq!(plan.remote, Some(("origin".into(), "main".into())));
    let err = repo
        .delete_branch_in(&plan, DeleteWhere::Local, true, &p)
        .wait()
        .unwrap_err();
    assert!(err.to_string().contains("checked out"), "{err}");

    // A pushed branch with one commit only on it.
    git(&dir, &["checkout", "-q", "-b", "feat"]);
    commit(&dir, "g", "only on feat");
    git(&dir, &["push", "-q", "-u", "origin", "feat"]);
    git(&dir, &["checkout", "-q", "main"]);
    let plan = repo.delete_plan("feat", None).wait().unwrap();
    assert!(plan.local && !plan.checked_out);
    assert_eq!(plan.remote, Some(("origin".into(), "feat".into())));
    // Deleting one copy loses nothing (the other holds it); both loses the commit.
    assert!(
        repo.lost_commits(&plan, DeleteWhere::Local)
            .wait()
            .unwrap()
            .is_empty()
    );
    assert!(
        repo.lost_commits(&plan, DeleteWhere::Remote)
            .wait()
            .unwrap()
            .is_empty()
    );
    let lost = repo.lost_commits(&plan, DeleteWhere::Both).wait().unwrap();
    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].summary, "only on feat");

    // Remote only: the local branch stays, a backup ref is written.
    repo.delete_branch_in(&plan, DeleteWhere::Remote, false, &p)
        .wait()
        .unwrap();
    assert!(!on_remote("feat"));
    assert!(repo.branch_exists("feat").wait());
    assert!(
        repo.backups()
            .wait()
            .unwrap()
            .iter()
            .any(|b| b.action == "delete-remote-branch")
    );
    // Now the local copy is the last: it would lose the commit, so -d refuses.
    git(&dir, &["fetch", "-q", "--prune"]);
    let plan = repo.delete_plan("feat", None).wait().unwrap();
    assert_eq!(plan.remote, None);
    assert_eq!(
        repo.lost_commits(&plan, DeleteWhere::Local)
            .wait()
            .unwrap()
            .len(),
        1
    );
    assert!(
        repo.delete_branch_in(&plan, DeleteWhere::Remote, false, &p)
            .wait()
            .is_err()
    );
    let err = repo
        .delete_branch_in(&plan, DeleteWhere::Local, false, &p)
        .wait()
        .unwrap_err();
    assert!(is_unmerged_error(&err), "{err}");
    repo.delete_branch_in(&plan, DeleteWhere::Local, true, &p)
        .wait()
        .unwrap();
    assert!(!repo.branch_exists("feat").wait());

    // Both at once, and a remote row naming its copy.
    git(&dir, &["checkout", "-q", "-b", "both"]);
    git(&dir, &["push", "-q", "-u", "origin", "both"]);
    git(&dir, &["checkout", "-q", "main"]);
    let plan = repo
        .delete_plan("both", Some(("origin", "both")))
        .wait()
        .unwrap();
    repo.delete_branch_in(&plan, DeleteWhere::Both, false, &p)
        .wait()
        .unwrap();
    assert!(!on_remote("both"));
    assert!(!repo.branch_exists("both").wait());
}

#[test]
fn tags_lightweight_annotated_pushed_and_deleted() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, remote, repo) = with_remote(tmp.path());
    assert!(repo.create_tag("bad tag", "HEAD", None).wait().is_err());
    repo.create_tag("v1", "HEAD", None).wait().unwrap();
    repo.create_tag("v2", "HEAD", Some("Release \"two\"\n\n-- notes"))
        .wait()
        .unwrap();
    assert_eq!(git(&dir, &["cat-file", "-t", "v1"]).trim(), "commit");
    assert_eq!(git(&dir, &["cat-file", "-t", "v2"]).trim(), "tag");
    assert!(git(&dir, &["tag", "-l", "-n9", "v2"]).contains("Release \"two\""));
    repo.push_tag("origin", "v2", &Progress::default())
        .wait()
        .unwrap();
    assert_eq!(git(&remote, &["tag", "-l"]).trim(), "v2");
    let on_remote = repo.remote_tags("origin").wait().unwrap();
    assert!(on_remote.contains("v2") && !on_remote.contains("v1"));
    repo.delete_tag("v1").wait().unwrap();
    assert_eq!(git(&dir, &["tag", "-l"]).trim(), "v2");
}

#[test]
fn upstream_ahead_behind_fetch_prune_and_remote_checkout() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, remote, repo) = with_remote(tmp.path());
    // A second clone moves the remote on and adds a branch.
    let other = tmp.path().join("other");
    git(
        tmp.path(),
        &["clone", "-q", remote.to_str().unwrap(), "other"],
    );
    commit(&other, "o", "remote work");
    git(
        &other,
        &["push", "-q", "origin", "main", "HEAD:refs/heads/topic"],
    );
    commit(&dir, "l", "local work");

    repo.fetch_all(Mode::Background, &Progress::default())
        .wait()
        .unwrap();
    let refs = repo.refs().wait().unwrap();
    let main = refs
        .iter()
        .find(|r| r.kind == RefKind::Branch && r.name == "main")
        .unwrap();
    assert_eq!(main.upstream.as_deref(), Some("origin/main"));
    assert_eq!((main.ahead, main.behind), (1, 1));
    assert!(refs.iter().any(|r| r.name == "origin/topic"));
    assert_eq!(repo.remotes().wait().unwrap(), vec!["origin".to_string()]);
    assert_eq!(repo.remote_urls().wait().unwrap()[0].0, "origin");

    // Diverged: a fast-forward-only pull fails with a recognisable error.
    let err = repo
        .pull(PullMode::FfOnly, &Progress::default())
        .wait()
        .unwrap_err();
    assert!(is_diverged_error(&err), "{err}");
    repo.pull(PullMode::Rebase, &Progress::default())
        .wait()
        .unwrap();
    assert_eq!(git(&dir, &["rev-list", "--count", "HEAD"]).trim(), "3");

    // Remote branch -> tracking branch, then upstream set by hand.
    repo.checkout_remote("origin/topic", "topic")
        .wait()
        .unwrap();
    assert_eq!(
        git(&dir, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]).trim(),
        "origin/topic"
    );
    repo.create_branch("side", "HEAD", false).wait().unwrap();
    repo.set_upstream("side", "origin/main").wait().unwrap();
    assert_eq!(
        git(&dir, &["rev-parse", "--abbrev-ref", "side@{upstream}"]).trim(),
        "origin/main"
    );

    // Deleting the remote branch from elsewhere, then fetch --prune drops it here.
    git(&other, &["push", "-q", "origin", "--delete", "topic"]);
    repo.fetch_all(Mode::User, &Progress::default())
        .wait()
        .unwrap();
    let refs = repo.refs().wait().unwrap();
    assert!(!refs.iter().any(|r| r.name == "origin/topic"));
    assert!(refs.iter().find(|r| r.name == "topic").unwrap().gone);

    // Delete a remote branch from the app.
    git(&dir, &["push", "-q", "origin", "side"]);
    repo.delete_remote_branch("origin", "side", &Progress::default())
        .wait()
        .unwrap();
    assert!(
        git(&remote, &["branch", "--list", "side"])
            .trim()
            .is_empty()
    );
}

#[test]
fn force_with_lease_is_refused_when_the_remote_moved() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, remote, repo) = with_remote(tmp.path());
    let other = tmp.path().join("other");
    git(
        tmp.path(),
        &["clone", "-q", remote.to_str().unwrap(), "other"],
    );
    // Someone else pushes; we rewrite our commit without fetching.
    commit(&other, "o", "theirs");
    git(&other, &["push", "-q"]);
    git(&dir, &["commit", "-q", "--amend", "-m", "rewritten"]);
    assert!(repo.push_branch(true, false, &Progress::default()).is_err());
    assert!(
        repo.push_branch(true, true, &Progress::default()).is_err(),
        "the lease protects their commit"
    );
    assert_eq!(git(&remote, &["log", "-1", "--format=%s"]).trim(), "theirs");
    // A fetch alone is not enough: the branch never included their commit
    // (`--force-if-includes`), so it is still refused.
    repo.fetch_all(Mode::User, &Progress::default())
        .wait()
        .unwrap();
    assert!(
        repo.push_branch(true, true, &Progress::default()).is_err(),
        "fetched but not looked at"
    );
    assert_eq!(git(&remote, &["log", "-1", "--format=%s"]).trim(), "theirs");
    // Once the branch has taken in what was fetched (here: moved onto it, then rewritten),
    // the force push goes through.
    git(&dir, &["reset", "-q", "--keep", "origin/main"]);
    git(&dir, &["commit", "-q", "--amend", "-m", "rewritten"]);
    repo.push_branch(true, true, &Progress::default()).unwrap();
    assert_eq!(
        git(&remote, &["log", "-1", "--format=%s"]).trim(),
        "rewritten"
    );
}

#[test]
fn a_force_push_without_an_upstream_is_previewed_and_backed_up() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, remote, repo) = with_remote(tmp.path());
    commit(&dir, "o", "replaced");
    git(&dir, &["push", "-q", "origin", "main"]);
    let replaced = git(&dir, &["rev-parse", "HEAD"]);
    git(&dir, &["branch", "--unset-upstream"]);
    git(&dir, &["commit", "-q", "--amend", "-m", "rewritten"]);
    let p = repo.preview(&crate::git::preview::Risky::ForcePush);
    let p = p.wait().unwrap();
    assert_eq!(p.lost.len(), 1, "the confirmation names it");
    assert!(!p.remote_moved);
    repo.push_branch(false, true, &Progress::default()).unwrap();
    let on_remote = git(&remote, &["log", "-1", "--format=%s"]);
    assert_eq!(on_remote.trim(), "rewritten");
    let backups = repo.backups().wait().unwrap();
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].what, "remotes/origin/main");
    assert_eq!(backups[0].id, replaced.trim());
}

#[test]
fn clones_with_progress_and_cancels() {
    let tmp = tempfile::tempdir().unwrap();
    let (_dir, remote, _repo) = with_remote(tmp.path());
    let dest = tmp.path().join("cloned");
    let log = CommandLog::default();
    clone(
        Path::new("git"),
        remote.to_str().unwrap(),
        &dest,
        &log,
        &Progress::default(),
    )
    .wait()
    .unwrap();
    assert!(dest.join("f").exists());
    assert!(
        log.snapshot()[0]
            .display
            .starts_with("git clone --progress --")
    );
    let p = Progress::default();
    p.cancel();
    let res = clone(
        Path::new("git"),
        remote.to_str().unwrap(),
        &tmp.path().join("c2"),
        &log,
        &p,
    )
    .wait();
    assert!(res.is_ok() || matches!(res, Err(GitError::Cancelled)));
}

/// Opening `upstream/main` never touches a `main` that follows `origin`: it gets its own branch.
#[test]
fn another_remotes_namesake_opens_as_a_branch_of_its_own() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, remote, repo) = with_remote(tmp.path());
    git(
        &dir,
        &["remote", "add", "upstream", remote.to_str().unwrap()],
    );
    git(&dir, &["fetch", "-q", "upstream"]);
    let remotes = ["origin".to_string(), "upstream".to_string()];
    let name = |b: &str| repo.local_branch_for(b, &remotes).wait().unwrap();
    assert_eq!(name("origin/main").as_deref(), Some("main"));
    assert_eq!(name("upstream/main").as_deref(), Some("upstream-main"));
    assert_eq!(name("nowhere/main"), None);
    repo.checkout_remote("upstream/main", "upstream-main")
        .wait()
        .unwrap();
    // Opened again, it is the same branch; one that follows nothing is taken as it is.
    assert_eq!(name("upstream/main").as_deref(), Some("upstream-main"));
    git(&dir, &["branch", "--unset-upstream", "main"]);
    assert_eq!(name("upstream/main").as_deref(), Some("main"));
}

/// Pull with rebase replays a merge made here as a merge, not as its commits in a line.
#[test]
fn a_rebasing_pull_keeps_a_local_merge() {
    let tmp = tempfile::tempdir().unwrap();
    let (dir, remote, repo) = with_remote(tmp.path());
    git(
        tmp.path(),
        &["clone", "-q", remote.to_str().unwrap(), "other"],
    );
    let other = tmp.path().join("other");
    commit(&other, "o", "remote work");
    git(&other, &["push", "-q", "origin", "main"]);
    git(&dir, &["switch", "-q", "-c", "side"]);
    commit(&dir, "s", "side work");
    git(&dir, &["switch", "-q", "main"]);
    git(&dir, &["merge", "-q", "--no-ff", "-m", "join side", "side"]);
    repo.pull(PullMode::Rebase, &Progress::default())
        .wait()
        .unwrap();
    let merges = git(&dir, &["log", "--merges", "--format=%s"]);
    assert_eq!(merges.trim(), "join side");
    assert_eq!(
        git(&dir, &["rev-list", "--count", "HEAD..origin/main"]).trim(),
        "0"
    );
}

/// A branch that syncs with nothing pulls from the remote's branch of the same name and keeps the
/// link; one the remote does not have stays unlinked, and the pull says why.
#[test]
fn pull_links_a_branch_to_its_copy_on_the_remote() {
    let tmp = tempfile::tempdir().unwrap();
    let origin = tmp.path().join("origin");
    std::fs::create_dir(&origin).unwrap();
    git(&origin, &["init", "-q", "-b", "main"]);
    git(&origin, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(tmp.path(), &["clone", "-q", "origin", "here"]);
    let dir = tmp.path().join("here");
    git(&dir, &["branch", "--unset-upstream"]);
    git(&origin, &["commit", "-q", "--allow-empty", "-m", "two"]);
    let repo = user_repo(&dir);
    let pull = || smol::block_on(repo.pull(PullMode::FfOnly, &Progress::default()));
    pull().unwrap();
    assert_eq!(git(&dir, &["log", "-1", "--format=%s"]).trim(), "two");
    let upstream = ["rev-parse", "--abbrev-ref", "main@{upstream}"];
    assert_eq!(git(&dir, &upstream).trim(), "origin/main");

    // Made on the server since the last fetch: not known here until the pull looks.
    git(&dir, &["checkout", "-q", "--no-track", "-b", "later"]);
    git(&origin, &["checkout", "-q", "-b", "later"]);
    git(&origin, &["commit", "-q", "--allow-empty", "-m", "three"]);
    pull().unwrap();
    assert_eq!(git(&dir, &["log", "-1", "--format=%s"]).trim(), "three");

    git(&dir, &["checkout", "-q", "--no-track", "-b", "only-here"]);
    let GitError::Failed { stderr, .. } = pull().unwrap_err() else {
        panic!("git refused it");
    };
    use crate::git::problem::{Problem, classify};
    assert_eq!(classify(&stderr), Some(Problem::NotOnServer));
}

/// A branch can be told to sync with one the server does not have yet; the next push makes it.
/// Until then a pull has nothing to fetch. One with another name is refused by a plain push.
#[test]
fn a_branch_syncs_with_one_that_is_not_there_yet() {
    use crate::git::problem::{Problem, classify};
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("here");
    std::fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&dir, &["clone", "-q", "--bare", ".", "../server.git"]);
    git(&dir, &["remote", "add", "origin", "../server.git"]);
    git(&dir, &["fetch", "-q"]);
    git(
        &dir,
        &["checkout", "-q", "-b", "fix", "--track", "origin/main"],
    );
    let repo = user_repo(&dir);
    let why = |r: Result<(), GitError>| match r.unwrap_err() {
        GitError::Failed { stderr, .. } => classify(&stderr),
        other => panic!("{other}"),
    };
    let push = || repo.push_branch(true, false, &Progress::default());
    assert_eq!(why(push()), Some(Problem::OtherName));

    assert!(repo.set_upstream("fix", "nowhere/fix").wait().is_err());
    repo.set_upstream("fix", "origin/fix").wait().unwrap();
    let pull = smol::block_on(repo.pull(PullMode::FfOnly, &Progress::default()));
    assert_eq!(why(pull), Some(Problem::NotOnServer));
    push().unwrap();
    assert!(git(&tmp.path().join("server.git"), &["branch"]).contains("fix"));
}
