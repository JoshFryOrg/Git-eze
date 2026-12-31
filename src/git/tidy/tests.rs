use super::*;
use crate::git::Wait as _;
use crate::git::repo::testutil::{git, init, user_repo};

/// A server, a clone in `here` on `main`, and a branch `fix` with one pushed commit, merged into
/// `main` on the server as a merge commit or a squash.
struct Set {
    tmp: tempfile::TempDir,
    here: PathBuf,
    merged: Merged,
}

fn merged_set(squash: bool, in_worktree: bool) -> Set {
    let tmp = tempfile::tempdir().unwrap();
    let here = tmp.path().join("here");
    std::fs::create_dir(&here).unwrap();
    init(&here);
    git(&here, &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&here, &["clone", "-q", "--bare", ".", "../server.git"]);
    git(&here, &["remote", "add", "origin", "../server.git"]);
    git(&here, &["push", "-q", "-u", "origin", "main"]);
    let at = if in_worktree {
        git(&here, &["worktree", "add", "-q", "-b", "fix", "../fix"]);
        tmp.path().join("fix")
    } else {
        git(&here, &["switch", "-q", "-c", "fix"]);
        here.clone()
    };
    std::fs::write(at.join("a.txt"), "a\n").unwrap();
    git(&at, &["add", "a.txt"]);
    git(&at, &["commit", "-q", "-m", "fix it"]);
    git(&at, &["push", "-q", "-u", "origin", "fix"]);
    let head = git(&at, &["rev-parse", "HEAD"]).trim().to_string();
    git(&here, &["clone", "-q", "../server.git", "../other"]);
    let other = tmp.path().join("other");
    for (k, v) in [
        ("user.name", "Bob Johnson"),
        ("user.email", "bob@example.com"),
    ] {
        git(&other, &["config", k, v]);
    }
    if squash {
        git(&other, &["merge", "-q", "--squash", "origin/fix"]);
        git(&other, &["commit", "-q", "-m", "fix it (#7)"]);
    } else {
        git(
            &other,
            &["merge", "-q", "--no-ff", "origin/fix", "-m", "Merge #7"],
        );
    }
    git(&other, &["push", "-q", "origin", "main"]);
    let merged = Merged {
        number: 7,
        branch: "fix".into(),
        base: "main".into(),
        head,
    };
    Set { tmp, here, merged }
}

fn branches(at: &Path) -> String {
    git(at, &["for-each-ref", "--format=%(refname)", "refs/heads"])
}

#[test]
fn the_folder_moves_to_the_base_and_the_branch_goes_here_and_on_the_server() {
    for squash in [false, true] {
        let set = merged_set(squash, false);
        let repo = user_repo(&set.here);
        let plan = repo.tidy_plan(&set.merged).wait().unwrap().unwrap();
        assert!(plan.switch);
        assert_eq!(plan.worktree, None);
        let copy = plan.remote.clone().unwrap();
        assert_eq!(
            (copy.remote.as_str(), copy.branch.as_str()),
            ("origin", "fix")
        );
        assert_eq!(copy.tip, set.merged.head);
        let done = repo.tidy(&plan, &Progress::default()).wait().unwrap();
        assert!(!done.base_left);
        assert_eq!(branches(&set.here), "refs/heads/main\n");
        assert_eq!(git(&set.here, &["branch", "--show-current"]), "main\n");
        assert!(set.here.join("a.txt").exists(), "main has the merge");
        let server = set.tmp.path().join("server.git");
        assert_eq!(branches(&server), "refs/heads/main\n");
        assert!(git(&set.here, &["for-each-ref", "refs/git-eze/backup"]).contains("fix"));
    }
}

#[test]
fn a_worktree_is_removed_from_inside_it_and_the_main_folder_catches_up() {
    let set = merged_set(false, true);
    let folder = set.tmp.path().join("fix");
    // The server deleted the branch at the merge.
    git(&set.tmp.path().join("server.git"), &["branch", "-D", "fix"]);
    let repo = user_repo(&folder);
    let plan = repo.tidy_plan(&set.merged).wait().unwrap().unwrap();
    assert!(!plan.switch);
    assert!(worktree::same_path(
        plan.worktree.as_ref().unwrap(),
        &folder
    ));
    repo.tidy(&plan, &Progress::default()).wait().unwrap();
    assert!(!folder.exists());
    assert_eq!(branches(&set.here), "refs/heads/main\n");
    assert!(set.here.join("a.txt").exists());
}

#[test]
fn nothing_is_touched_when_work_would_be_lost() {
    let set = merged_set(false, true);
    let folder = set.tmp.path().join("fix");
    let repo = user_repo(&set.here);
    let plan = || repo.tidy_plan(&set.merged).wait().unwrap();
    let good = plan().unwrap();

    std::fs::write(folder.join("new.txt"), "not added yet").unwrap();
    assert_eq!(plan(), Err(Stop::Changes(1)));
    assert!(repo.tidy(&good, &Progress::default()).wait().is_err());
    assert!(folder.join("new.txt").exists());
    std::fs::remove_file(folder.join("new.txt")).unwrap();

    // Somebody added to it on the server: that copy stays.
    let other = set.tmp.path().join("other");
    git(&other, &["switch", "-q", "fix"]);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "more"]);
    git(&other, &["push", "-q", "origin", "fix"]);
    git(&set.here, &["fetch", "-q"]);
    assert_eq!(plan().unwrap().remote, None);

    git(
        &folder,
        &["commit", "-q", "--allow-empty", "-m", "after the merge"],
    );
    assert_eq!(plan(), Err(Stop::Commits));
    assert!(repo.tidy(&good, &Progress::default()).wait().is_err());
    assert!(branches(&set.here).contains("fix"));

    let gone = Merged {
        branch: "never".into(),
        ..set.merged.clone()
    };
    assert_eq!(repo.tidy_plan(&gone).wait().unwrap(), Err(Stop::Gone));
}

#[test]
fn a_base_with_work_of_its_own_is_left_and_said() {
    let set = merged_set(false, true);
    git(&set.here, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    let repo = user_repo(&set.here);
    let plan = repo.tidy_plan(&set.merged).wait().unwrap().unwrap();
    let done = repo.tidy(&plan, &Progress::default()).wait().unwrap();
    assert!(done.base_left);
    assert_eq!(git(&set.here, &["log", "-1", "--format=%s"]), "mine\n");
}

#[test]
fn branches_people_keep_are_told_apart() {
    assert!(is_long_lived("develop", Some("main")));
    assert!(is_long_lived("stable", Some("stable")));
    assert!(!is_long_lived("fix/main-menu", Some("main")));
}

/// Somebody pushes to the merged branch after the question was put: their work stays.
#[test]
fn work_pushed_after_the_question_stays_on_the_server() {
    let set = merged_set(false, true);
    let repo = user_repo(&set.here);
    git(&set.here, &["fetch", "-q"]);
    let plan = repo.tidy_plan(&set.merged).wait().unwrap().unwrap();
    assert!(plan.remote.is_some());
    let other = set.tmp.path().join("other");
    git(&other, &["switch", "-q", "fix"]);
    git(&other, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
    git(&other, &["push", "-q", "origin", "fix"]);
    let done = repo.tidy(&plan, &Progress::default()).wait().unwrap();
    assert!(done.remote_left);
    assert_eq!(branches(&set.here), "refs/heads/main\n");
    let server = set.tmp.path().join("server.git");
    let last = |b: &str| git(&server, &["log", "-1", "--format=%s", b]);
    assert_eq!(last("fix"), "theirs\n");

    // Even when it lands after the last look, and something else fetches it: only the commit that
    // was checked may be deleted.
    git(&set.here, &["fetch", "-q"]);
    let copy = plan.remote.unwrap();
    let deleted = repo.delete_copy(&copy, &Progress::default()).wait();
    assert!(deleted.is_err());
    assert_eq!(last("fix"), "theirs\n");
}
