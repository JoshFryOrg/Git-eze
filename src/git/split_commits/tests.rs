use std::path::{Path, PathBuf};

use super::*;
use crate::git::Wait as _;
use crate::git::repo::testutil::{git, init, user_repo};

/// Twelve lines, so a change near the top and one near the end are two hunks.
fn twelve(first: &str, last: &str) -> String {
    let middle: String = (2..12).map(|n| format!("line {n}\n")).collect();
    format!("{first}\n{middle}{last}\n")
}

struct Place {
    _tmp: tempfile::TempDir,
    dir: PathBuf,
    repo: Repo,
}

/// A repository with one commit holding `files`.
fn place(files: &[(&str, &[u8])]) -> Place {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("w");
    std::fs::create_dir(&dir).unwrap();
    init(&dir);
    for (p, text) in files {
        write(&dir, p, text);
    }
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "Start"]);
    let repo = user_repo(&dir);
    Place {
        _tmp: tmp,
        dir,
        repo,
    }
}

fn write(dir: &Path, path: &str, text: impl AsRef<[u8]>) {
    let p = dir.join(path);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// Every file in the work tree with its bytes.
fn on_disk(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(d) = folders.pop() {
        for e in std::fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            if p.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            match p.is_dir() {
                true => folders.push(p),
                false => all.push((p.clone(), std::fs::read(&p).unwrap())),
            }
        }
    }
    all.sort();
    all
}

fn group(message: &str, changes: &[usize]) -> Group {
    Group {
        message: message.into(),
        changes: changes.to_vec(),
    }
}

/// The changes to `path`.
fn of(work: &Work, path: &str) -> Vec<usize> {
    (0..work.changes.len())
        .filter(|c| work.path(*c) == path)
        .collect()
}

fn commit(p: &Place, work: &Work, groups: &[Group]) -> Result<Made, SplitError> {
    p.repo
        .commit_groups(work, groups, &Progress::default())
        .wait()
}

fn subjects(dir: &Path) -> Vec<String> {
    let out = git(dir, &["log", "--reverse", "--format=%s"]);
    out.lines().map(str::to_string).collect()
}

fn status(dir: &Path) -> String {
    git(dir, &["status", "--porcelain", "-uall"])
}

#[test]
fn every_kind_of_change_lands_once_and_no_file_is_touched() {
    let crlf = twelve("one", "twelve").replace('\n', "\r\n");
    let p = place(&[
        ("both.txt", twelve("one", "twelve").as_bytes()),
        ("crlf.txt", crlf.as_bytes()),
        ("gone.txt", b"bye\n"),
        ("old name.txt", twelve("a name", "changes").as_bytes()),
        ("picture.bin", b"\0\x01\x02"),
        ("latin.txt", b"caf\xe9\n1\n2\n3\n4\n5\n6\n7\n8\n9\nend"),
        ("was-file", b"a file\n"),
    ]);
    write(&p.dir, "both.txt", twelve("ONE", "TWELVE"));
    write(
        &p.dir,
        "crlf.txt",
        crlf.replace("one", "ONE").replace("twelve", "12"),
    );
    std::fs::remove_file(p.dir.join("gone.txt")).unwrap();
    std::fs::rename(p.dir.join("old name.txt"), p.dir.join("new n\u{e9}.txt")).unwrap();
    write(&p.dir, "picture.bin", b"\0\x03");
    // Not UTF-8, and the last line gains the newline it never had.
    write(
        &p.dir,
        "latin.txt",
        b"th\xe9\n1\n2\n3\n4\n5\n6\n7\n8\n9\nend\nmore",
    );
    std::fs::remove_file(p.dir.join("was-file")).unwrap();
    write(&p.dir, "was-file/inside.txt", "a folder now\n");
    write(&p.dir, "new/deep.txt", "untracked\n");
    let before = on_disk(&p.dir);

    let work = p.repo.read_work().wait().unwrap();
    assert_eq!(of(&work, "both.txt").len(), 2);
    assert_eq!(of(&work, "crlf.txt").len(), 2);
    assert_eq!(of(&work, "latin.txt").len(), 2);
    assert_eq!(work.piece(of(&work, "both.txt")[1]), Some((2, 2)));
    assert!(work.text(of(&work, "both.txt")[1]).contains("+TWELVE"));
    assert!(!work.text(of(&work, "both.txt")[1]).contains("+ONE"));
    assert_eq!(
        of(&work, "new n\u{e9}.txt").len(),
        1,
        "a rename is one change"
    );
    // The file that made way for a folder goes with it.
    assert_eq!(work.changes[of(&work, "was-file")[0]].files.len(), 2);

    // Alternate changes, last ones first: every split file is in both commits.
    let all: Vec<usize> = (0..work.changes.len()).rev().collect();
    let (a, b): (Vec<usize>, Vec<usize>) = all.into_iter().partition(|c| c % 2 == 1);
    let made = commit(&p, &work, &[group("Odd", &a), group("Even", &b)]).unwrap();
    assert!(made.stopped.is_none(), "{made:?}");
    assert_eq!(made.commits.len(), 2);
    assert_eq!(subjects(&p.dir), ["Start", "Odd", "Even"]);
    assert_eq!(
        on_disk(&p.dir),
        before,
        "the files are byte for byte the same"
    );
    assert_eq!(status(&p.dir), "");
    let tree = git(&p.dir, &["rev-parse", "HEAD^{tree}"]);
    assert_eq!(tree.trim(), work.tree);
}

/// Same size, same second as the index: only git's own check of such files can see the edit.
#[test]
fn an_edit_in_the_second_it_was_staged_is_seen() {
    let p = place(&[]);
    git(&p.dir, &["config", "core.trustctime", "false"]);
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
    let back_then = |path: &str| {
        let file = std::fs::File::options().write(true).open(p.dir.join(path));
        file.unwrap().set_modified(then).unwrap();
    };
    write(&p.dir, "a.txt", "one\n");
    back_then("a.txt");
    git(&p.dir, &["add", "a.txt"]);
    git(&p.dir, &["commit", "-q", "-m", "One"]);
    write(&p.dir, "a.txt", "two\n");
    back_then("a.txt");
    back_then(".git/index");
    let work = p.repo.read_work().wait().unwrap();
    assert_eq!(of(&work, "a.txt").len(), 1);
}

#[test]
fn a_hunk_is_committed_alone_and_the_rest_stays() {
    let p = place(&[("a.txt", twelve("one", "twelve").as_bytes())]);
    write(&p.dir, "a.txt", twelve("ONE\nadded", "TWELVE"));
    write(&p.dir, "left.txt", "not yet\n");
    let before = on_disk(&p.dir);
    let work = p.repo.read_work().wait().unwrap();
    let second = of(&work, "a.txt")[1];
    commit(&p, &work, &[group("The end first", &[second])]).unwrap();
    assert_eq!(
        git(&p.dir, &["show", "HEAD:a.txt"]),
        twelve("one", "TWELVE")
    );
    assert_eq!(status(&p.dir), " M a.txt\n?? left.txt\n");
    assert_eq!(on_disk(&p.dir), before);
}

#[test]
fn what_was_staged_and_not_committed_stays_staged() {
    let p = place(&[
        ("a.txt", twelve("one", "twelve").as_bytes()),
        ("b.txt", b"b\n"),
        ("part.txt", twelve("one", "twelve").as_bytes()),
    ]);
    write(&p.dir, "a.txt", twelve("ONE", "TWELVE"));
    write(&p.dir, "b.txt", "B\n");
    write(&p.dir, "part.txt", twelve("ONE", "twelve"));
    git(&p.dir, &["add", "-A"]);
    write(&p.dir, "part.txt", twelve("ONE", "TWELVE"));
    let work = p.repo.read_work().wait().unwrap();
    assert_eq!(of(&work, "part.txt").len(), 1, "staged in part: whole");
    let first = of(&work, "a.txt")[0];
    commit(&p, &work, &[group("One", &[first])]).unwrap();
    assert_eq!(status(&p.dir), "M  a.txt\nM  b.txt\nMM part.txt\n");
    let staged = git(&p.dir, &["show", ":part.txt"]);
    assert_eq!(staged, twelve("ONE", "twelve"));

    let work = p.repo.read_work().wait().unwrap();
    let part = of(&work, "part.txt");
    commit(&p, &work, &[group("Part", &part)]).unwrap();
    assert_eq!(status(&p.dir), "M  a.txt\nM  b.txt\n");
}

fn hook(dir: &Path, body: &str) {
    let hooks = dir.join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let f = hooks.join("pre-commit");
    std::fs::write(&f, format!("#!/bin/sh\n{body}\n")).unwrap();
    #[cfg(unix)]
    crate::git::repo::testutil::make_executable(&f);
}

#[test]
fn a_refused_commit_stops_there_and_changes_nothing_else() {
    let p = place(&[("a.txt", b"a\n"), ("b.txt", b"b\n"), ("c.txt", b"c\n")]);
    for f in ["a.txt", "b.txt", "c.txt"] {
        write(&p.dir, f, "changed\n");
    }
    git(&p.dir, &["add", "c.txt"]);
    // The hook sees each commit's own files, not everything.
    hook(
        &p.dir,
        "if git diff --cached --name-only | grep -q b.txt; then echo 'b is not allowed' >&2; exit 1; fi",
    );
    let before = on_disk(&p.dir);
    let work = p.repo.read_work().wait().unwrap();
    let one = |f: &str| of(&work, f);
    let groups = [
        group("A", &one("a.txt")),
        group("B", &one("b.txt")),
        group("C", &one("c.txt")),
    ];
    let made = commit(&p, &work, &groups).unwrap();
    assert_eq!(made.commits.len(), 1);
    let why = made.stopped.unwrap().to_string();
    assert!(why.contains("b is not allowed"), "{why}");
    assert_eq!(subjects(&p.dir), ["Start", "A"]);
    assert_eq!(status(&p.dir), " M b.txt\nM  c.txt\n");
    assert_eq!(on_disk(&p.dir), before);
}

#[test]
fn a_hook_that_adds_to_a_commit_is_followed() {
    let p = place(&[("a.txt", b"a\n"), ("log.txt", b"0\n")]);
    write(&p.dir, "a.txt", "A\n");
    hook(&p.dir, "echo 1 > log.txt; git add log.txt");
    let work = p.repo.read_work().wait().unwrap();
    let made = commit(&p, &work, &[group("A", &[0])]).unwrap();
    assert!(made.stopped.is_none(), "{made:?}");
    assert_eq!(git(&p.dir, &["show", "HEAD:log.txt"]), "1\n");
    assert_eq!(status(&p.dir), "");
}

#[test]
fn the_first_commits_of_a_new_repository() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("w");
    std::fs::create_dir(&dir).unwrap();
    init(&dir);
    write(&dir, "a.txt", "a\n");
    write(&dir, "b.txt", "b\n");
    let p = Place {
        repo: user_repo(&dir),
        _tmp: tmp,
        dir,
    };
    let work = p.repo.read_work().wait().unwrap();
    assert_eq!(work.base, None);
    commit(&p, &work, &[group("A", &[0]), group("B", &[1])]).unwrap();
    assert_eq!(subjects(&p.dir), ["A", "B"]);
    assert_eq!(status(&p.dir), "");
}

#[test]
fn a_plan_that_no_longer_fits_is_refused() {
    let p = place(&[("a.txt", b"a\n")]);
    write(&p.dir, "a.txt", "b\n");
    let work = p.repo.read_work().wait().unwrap();
    write(&p.dir, "a.txt", "c\n");
    let r = commit(&p, &work, &[group("A", &[0])]);
    assert!(matches!(r, Err(SplitError::Changed)), "{r:?}");
    write(&p.dir, "a.txt", "b\n");
    git(&p.dir, &["commit", "-q", "--allow-empty", "-m", "Else"]);
    let r = commit(&p, &work, &[group("A", &[0])]);
    assert!(matches!(r, Err(SplitError::Changed)), "{r:?}");

    // Staged differently, with the file itself as it was.
    let stage = |text: &str| {
        write(&p.dir, "a.txt", text);
        git(&p.dir, &["add", "a.txt"]);
        write(&p.dir, "a.txt", "b\n");
    };
    stage("in part\n");
    let work = p.repo.read_work().wait().unwrap();
    stage("another part\n");
    let r = commit(&p, &work, &[group("A", &[0])]);
    assert!(matches!(r, Err(SplitError::Changed)), "{r:?}");
    assert_eq!(git(&p.dir, &["show", ":a.txt"]), "another part\n");
    git(&p.dir, &["reset", "-q"]);

    // Another branch at the same commit, and no branch at all.
    let work = p.repo.read_work().wait().unwrap();
    let head = || git(&p.dir, &["rev-parse", "HEAD"]);
    let before = head();
    for go in [
        &["switch", "-q", "-c", "other"][..],
        &["switch", "-q", "--detach"],
    ] {
        git(&p.dir, go);
        let r = commit(&p, &work, &[group("A", &[0])]);
        assert!(matches!(r, Err(SplitError::Changed)), "{go:?} {r:?}");
        assert_eq!(head(), before);
    }
    git(&p.dir, &["switch", "-q", "main"]);

    let cancelled = Progress::default();
    cancelled.cancel();
    let groups = [group("A", &[0])];
    let made = p.repo.commit_groups(&work, &groups, &cancelled);
    let made = made.wait().unwrap();
    assert!(made.commits.is_empty() && matches!(made.stopped, Some(GitError::Cancelled)));
    assert_eq!(status(&p.dir), " M a.txt\n");
}

/// What is staged while the commits are being made (here by a hook) is not written over.
#[test]
fn what_is_staged_meanwhile_stays_staged() {
    let p = place(&[("a.txt", b"a\n")]);
    write(&p.dir, "a.txt", "aa\n");
    write(&p.dir, "other", "staged later\n");
    let id = git(&p.dir, &["hash-object", "-w", "other"]);
    std::fs::remove_file(p.dir.join("other")).unwrap();
    let id = id.trim();
    let hook = format!(
        "#!/bin/sh\nunset GIT_INDEX_FILE\ngit update-index --cacheinfo 100644,{id},a.txt\n"
    );
    after_each_commit(&p.dir, &hook);
    let work = p.repo.read_work().wait().unwrap();
    let made = commit(&p, &work, &[group("A", &[0])]).unwrap();
    assert_eq!(made.commits.len(), 1);
    assert_eq!(git(&p.dir, &["show", "HEAD:a.txt"]), "aa\n");
    assert_eq!(git(&p.dir, &["show", ":a.txt"]), "staged later\n");
}

/// Sets the hook git runs after each commit.
fn after_each_commit(dir: &Path, hook: &str) {
    let file = dir.join(".git/hooks/post-commit");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, hook).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// A hook that moves to another branch at the new commit stops the rest of the plan there.
#[test]
fn a_branch_switched_between_two_commits_stops_the_rest() {
    let p = place(&[("a.txt", b"a\n"), ("b.txt", b"b\n")]);
    write(&p.dir, "a.txt", "aa\n");
    write(&p.dir, "b.txt", "bb\n");
    let hook = "#!/bin/sh\nunset GIT_INDEX_FILE\ngit branch other\n\
        git symbolic-ref HEAD refs/heads/other\n";
    after_each_commit(&p.dir, hook);
    let work = p.repo.read_work().wait().unwrap();
    let made = commit(&p, &work, &[group("A", &[0]), group("B", &[1])]).unwrap();
    assert_eq!(made.commits.len(), 1);
    assert!(made.stopped.is_some());
    assert_eq!(git(&p.dir, &["rev-list", "--count", "other"]).trim(), "2");
}

#[test]
fn a_conflict_is_refused() {
    let p = place(&[("a.txt", b"a\n")]);
    git(&p.dir, &["checkout", "-q", "-b", "side"]);
    write(&p.dir, "a.txt", "side\n");
    git(&p.dir, &["commit", "-qam", "Side"]);
    git(&p.dir, &["checkout", "-q", "main"]);
    write(&p.dir, "a.txt", "main\n");
    git(&p.dir, &["commit", "-qam", "Main"]);
    let _ = std::process::Command::new("git")
        .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
        .current_dir(&p.dir)
        .args(["-c", "user.name=T", "-c", "user.email=t@e", "merge", "side"])
        .output();
    let r = p.repo.read_work().wait();
    assert!(matches!(r, Err(SplitError::Unfinished)), "{r:?}");
}

#[test]
fn groups_are_checked_whoever_made_them() {
    let no = |g: &[Group]| check(g, 3).unwrap_err().to_string();
    assert_eq!(no(&[]), "there is nothing to commit");
    assert_eq!(no(&[group(" \n", &[0])]), "commit 1 has no message");
    assert_eq!(no(&[group("A", &[])]), "commit 1 has no changes");
    let twice = [group("A", &[0]), group("B", &[1, 0])];
    assert_eq!(no(&twice), "change 1 is in two commits");
    assert_eq!(no(&[group("A", &[3])]), "there is no change 4");
    assert!(check(&[group("A", &[2]), group("B", &[0])], 3).is_ok());
}

/// Many made-up edits through the real diff: any half of the hunks, then the other half, ends at
/// exactly the bytes on disk.
#[test]
fn any_split_of_any_edit_ends_at_the_same_bytes() {
    let mut seed = 7u32;
    let mut next = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % below
    };
    let p = place(&[]);
    for round in 0..5 {
        // Few different lines, so the same text turns up in many places.
        let line = |n: u32| ["a\n", "b\r\n", "\n", "}\n"][n as usize];
        let old: String = (0..60).map(|_| line(next(4))).collect();
        let mut new = String::new();
        for l in old.split_inclusive('\n') {
            match next(12) {
                0 => {}
                1 => new.push_str("new\n"),
                2 => new.push_str(&format!("{l}{l}")),
                _ => new.push_str(l),
            }
        }
        if next(2) == 0 {
            new.push_str("no newline at the end");
        }
        write(&p.dir, "f.txt", &old);
        git(&p.dir, &["add", "-A"]);
        git(&p.dir, &["commit", "-q", "--allow-empty", "-m", "Old"]);
        write(&p.dir, "f.txt", &new);
        let work = p.repo.read_work().wait().unwrap();
        let n = work.changes.len();
        let (a, b): (Vec<usize>, Vec<usize>) = (0..n).partition(|c| c % 2 == 0);
        let mut groups = vec![group("First", &a)];
        if !b.is_empty() {
            groups.push(group("Second", &b));
        }
        let made = commit(&p, &work, &groups).unwrap();
        assert!(made.stopped.is_none(), "round {round}: {made:?}");
        assert_eq!(status(&p.dir), "", "round {round}");
        let kept = git(&p.dir, &["show", "HEAD:f.txt"]);
        assert_eq!(kept, new, "round {round}");
        assert_eq!(std::fs::read_to_string(p.dir.join("f.txt")).unwrap(), new);
    }
}

#[test]
fn a_plan_is_carried_over_to_what_is_left() {
    let mut old = twelve("one", "twelve");
    old.push_str(&twelve("thirteen", "end"));
    let new = old.replace("one\n", "ONE\n").replace("end\n", "END\n");
    let new = new.replace("twelve\nthirteen", "12\n13");
    let p = place(&[("a.txt", old.as_bytes()), ("b.txt", b"b\n")]);
    write(&p.dir, "a.txt", &new);
    write(&p.dir, "b.txt", "B\n");
    let work = p.repo.read_work().wait().unwrap();
    assert_eq!(work.changes.len(), 4);
    let groups = [
        group("Middle", &[1]),
        group("Rest", &[2, 3]),
        group("", &[]),
    ];
    let go = Progress::default();
    let made = p.repo.commit_groups(&work, &groups[..1], &go);
    assert_eq!(made.wait().unwrap().commits.len(), 1);
    write(&p.dir, "b.txt", "edited since\n");
    let now = p.repo.read_work().wait().unwrap();
    let still = carry(&work, &now, &groups[1..]);
    // The end of a.txt is its second change now; b.txt is not what it was, so it is left out.
    assert_eq!(still, [group("Rest", &[1]), group("", &[])]);
    assert!(now.text(1).contains("+END"));
}
