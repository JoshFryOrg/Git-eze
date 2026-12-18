use super::*;
use crate::git::Wait;
use crate::git::history::InProgress;
use crate::git::repo::testutil::{git, init, user_repo};

fn rc(id: &str, msg: &str) -> RebaseCommit {
    RebaseCommit {
        id: id.into(),
        subject: msg.lines().next().unwrap_or_default().into(),
        message: msg.into(),
    }
}

fn item(id: &str, msg: &str, action: TodoAction) -> TodoItem {
    TodoItem {
        commit: rc(id, msg),
        action,
        new_message: None,
    }
}

#[test]
fn builds_and_renders_a_todo_that_reads_back() {
    let mut items = vec![
        item("a1", "one", TodoAction::Pick),
        item("b2", "two", TodoAction::Reword),
        item("c3", "three", TodoAction::Squash),
        item("d4", "four", TodoAction::Fixup),
        item("e5", "five", TodoAction::Edit),
        item("f6", "six", TodoAction::Drop),
    ];
    items[1].new_message = Some("two, better".into());
    let steps = build(&items).unwrap();
    assert_eq!(
        steps,
        vec![
            Step::Commit(TodoAction::Pick, "a1".into()),
            Step::Commit(TodoAction::Pick, "b2".into()),
            Step::Commit(TodoAction::Fixup, "c3".into()),
            Step::Commit(TodoAction::Fixup, "d4".into()),
            Step::Amend("two, better".into()),
            Step::Commit(TodoAction::Edit, "e5".into()),
            Step::Commit(TodoAction::Drop, "f6".into()),
        ]
    );
    let files = vec![PathBuf::from(r"C:\Temp dir\it's\m-0.txt")];
    let text = render(&steps, &files);
    let back = parse_todo(&text).unwrap();
    assert_eq!(
        back,
        vec![
            TodoLine::Commit(TodoAction::Pick, "a1".into()),
            TodoLine::Commit(TodoAction::Pick, "b2".into()),
            TodoLine::Commit(TodoAction::Fixup, "c3".into()),
            TodoLine::Commit(TodoAction::Fixup, "d4".into()),
            TodoLine::Exec(
                r"git commit --amend --allow-empty --no-verify -q -F 'C:/Temp dir/it'\''s/m-0.txt'"
                    .into()
            ),
            TodoLine::Commit(TodoAction::Edit, "e5".into()),
            TodoLine::Commit(TodoAction::Drop, "f6".into()),
        ]
    );
}

#[test]
fn reads_gits_own_todo() {
    let text = "pick 0123abc one\n# comment\n\ns 4567def two\nx make test\n";
    assert_eq!(
        parse_todo(text).unwrap(),
        vec![
            TodoLine::Commit(TodoAction::Pick, "0123abc".into()),
            TodoLine::Commit(TodoAction::Squash, "4567def".into()),
            TodoLine::Exec("make test".into()),
        ]
    );
    assert!(parse_todo("frobnicate 123").is_err());
    assert!(parse_todo("pick").is_err());
}

#[test]
fn squash_messages_join_and_refusals() {
    let group = vec![
        item("a", "one\n\nbody", TodoAction::Pick),
        item("b", "fix typo", TodoAction::Fixup),
        item("c", "two", TodoAction::Squash),
    ];
    assert_eq!(group_message(&group).unwrap(), "one\n\nbody\n\ntwo");
    assert_eq!(
        group_message(&[item("a", "one", TodoAction::Pick)]),
        None,
        "a plain pick keeps its message"
    );
    let mut stale = item("a", "one", TodoAction::Pick);
    stale.new_message = Some("typed for a squash since removed".into());
    assert_eq!(group_message(&[stale.clone()]), None);
    let typed = vec![stale, item("b", "two", TodoAction::Squash)];
    assert_eq!(
        group_message(&typed).unwrap(),
        "typed for a squash since removed",
        "a typed squash message wins over the joined one"
    );
    assert_eq!(
        build(&[item("a", "x", TodoAction::Squash)]),
        Err(TodoError::FoldsFirst)
    );
    assert_eq!(
        build(&[
            item("a", "x", TodoAction::Drop),
            item("b", "y", TodoAction::Fixup)
        ]),
        Err(TodoError::FoldsFirst)
    );
    assert_eq!(
        build(&[item("a", "x", TodoAction::Drop)]),
        Err(TodoError::AllDropped)
    );
    assert_eq!(build(&[]), Err(TodoError::Empty));
    let mut r = item("a", "x", TodoAction::Reword);
    r.new_message = Some("  ".into());
    assert_eq!(build(&[r]), Err(TodoError::EmptyMessage));
}

#[test]
fn shortcuts_plan_the_common_rewrites() {
    let cs = vec![rc("a", "one"), rc("b", "two"), rc("c", "three")];
    let ids =
        |items: Vec<TodoItem>| -> Vec<String> { items.into_iter().map(|i| i.commit.id).collect() };
    assert_eq!(
        ids(shortcuts::move_one(&cs, "a", true).unwrap()),
        ["b", "a", "c"]
    );
    assert_eq!(
        ids(shortcuts::move_one(&cs, "c", false).unwrap()),
        ["a", "c", "b"]
    );
    assert!(shortcuts::move_one(&cs, "c", true).is_none());
    assert!(shortcuts::move_one(&cs, "a", false).is_none());
    let sq = shortcuts::squash(&cs, &["c".into(), "b".into()], "joined").unwrap();
    assert_eq!(sq[1].new_message.as_deref(), Some("joined"));
    assert_eq!(sq[2].action, TodoAction::Squash);
    assert!(shortcuts::squash(&cs, &["a".into(), "c".into()], "x").is_none());
    assert_eq!(
        shortcuts::squash_message(&cs, &["c".into(), "b".into()]),
        "two\n\nthree"
    );
    let rw = shortcuts::reword(&cs, "b", "new");
    assert_eq!(rw[1].action, TodoAction::Reword);
    assert_eq!(rw[0].action, TodoAction::Pick);
}

#[test]
fn parses_the_rebase_log() {
    let raw = b"aaa\x1fppp\x1fone\x1fone\n\nbody\n\0\nbbb\x1fp1 p2\x1fmerge\x1fmerge\n\0";
    let (cs, merges) = parse_rebase_log(raw).unwrap();
    assert_eq!(cs.len(), 1, "the merge is left out of the list");
    assert_eq!(cs[0].message, "one\n\nbody");
    assert_eq!(merges, 1);
    assert!(parse_rebase_log(b"garbage\0").is_err());
}

#[test]
fn helper_copies_the_prepared_todo() {
    let tmp = tempfile::tempdir().unwrap();
    let (src, dst) = (tmp.path().join("a"), tmp.path().join("b"));
    std::fs::write(&src, "pick x\n").unwrap();
    std::fs::write(&dst, "git's\n").unwrap();
    let args: Vec<std::ffi::OsString> = vec![
        "git-eze".into(),
        SEQUENCE_EDITOR_FLAG.into(),
        src.into(),
        dst.clone().into(),
    ];
    assert_eq!(helper_main(&args), Some(0));
    assert_eq!(std::fs::read_to_string(dst).unwrap(), "pick x\n");
    assert_eq!(helper_main(&["git-eze".into(), "C:/repo".into()]), None);
}

// In temp repos, driving the real binary as the sequence editor

/// The app's binary, built by `cargo test` (the integration test in `tests/` needs it), copied
/// into a folder whose name has spaces and a quote so the quoting is exercised.
fn editor_exe(tmp: &Path) -> PathBuf {
    // Cargo names the binary for unit tests too; fall back to searching up from the test
    // binary for `debug/git-eze(.exe)` on older Cargo.
    let name = format!("git-eze{}", std::env::consts::EXE_SUFFIX);
    let built = option_env!("CARGO_BIN_EXE_git-eze")
        .map(PathBuf::from)
        .or_else(|| {
            let me = std::env::current_exe().unwrap();
            me.ancestors()
                .map(|a| a.join(&name))
                .find(|p| p.is_file() && *p != me)
        })
        .expect("the git-eze binary: run the whole `cargo test`, which builds it");
    assert!(built.exists(), "{} is missing", built.display());
    let dir = tmp.join("app folder's copy");
    std::fs::create_dir_all(&dir).unwrap();
    let exe = dir.join(format!("rusty git{}", std::env::consts::EXE_SUFFIX));
    std::fs::copy(&built, &exe).unwrap();
    exe
}

/// A repo in a folder with spaces, with three commits on top of a base, and an editor that
/// fails: any editor git opened would stop the rebase.
fn setup() -> (tempfile::TempDir, PathBuf, Repo, PathBuf, Vec<String>) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("my repo");
    std::fs::create_dir_all(&dir).unwrap();
    init(&dir);
    let mut ids = Vec::new();
    for (f, t, m) in [
        ("base.txt", "base\n", "base"),
        ("a.txt", "a\n", "add a"),
        ("b.txt", "b\n", "add b"),
        ("c.txt", "c\n", "add c"),
    ] {
        std::fs::write(dir.join(f), t).unwrap();
        git(&dir, &["add", "--", f]);
        git(&dir, &["commit", "-q", "-m", m]);
        ids.push(git(&dir, &["rev-parse", "HEAD"]).trim().to_string());
    }
    let mut repo = user_repo(&dir);
    repo.git.env.push(("GIT_EDITOR".into(), "false".into()));
    let exe = editor_exe(tmp.path());
    (tmp, dir, repo, exe, ids)
}

#[test]
fn keeping_merges_rebuilds_the_merge_on_the_new_base() {
    let (_tmp, dir, repo, _exe, ids) = setup();
    // topic: from "add a", a side branch merged back in, then rebased onto main's new commit.
    git(&dir, &["switch", "-q", "-c", "topic", &ids[1]]);
    git(&dir, &["switch", "-q", "-c", "side"]);
    std::fs::write(dir.join("s.txt"), "s\n").unwrap();
    git(&dir, &["add", "--", "s.txt"]);
    git(&dir, &["commit", "-q", "-m", "side work"]);
    git(&dir, &["switch", "-q", "topic"]);
    std::fs::write(dir.join("t.txt"), "t\n").unwrap();
    git(&dir, &["add", "--", "t.txt"]);
    git(&dir, &["commit", "-q", "-m", "topic work"]);
    git(&dir, &["merge", "-q", "--no-ff", "--no-edit", "side"]);
    let range = repo
        .rebase_range(&Base::Onto("main".into()))
        .wait()
        .unwrap()
        .unwrap();
    assert_eq!(range.merges, 1);
    repo.rebase_keeping_merges(&Base::Onto("main".into()), false)
        .wait()
        .unwrap();
    let merges = git(&dir, &["rev-list", "--merges", "main..HEAD"]);
    assert_eq!(merges.lines().count(), 1, "the merge is still there");
    assert_eq!(
        git(&dir, &["merge-base", "--is-ancestor", &ids[3], "HEAD"]),
        "",
        "now on top of main"
    );
}

fn subjects(dir: &Path) -> Vec<String> {
    git(dir, &["log", "--format=%s"])
        .lines()
        .map(str::to_string)
        .collect()
}

fn range(repo: &Repo, base: &str) -> Vec<RebaseCommit> {
    repo.rebase_range(&Base::Commit(base.into()))
        .wait()
        .unwrap()
        .unwrap()
        .commits
}

#[test]
fn reorders_rewords_squashes_and_drops_without_an_editor() {
    let (_tmp, dir, repo, exe, ids) = setup();
    let cs = range(&repo, &ids[0]);
    assert_eq!(cs.len(), 3);
    // Newest first in the log: c, b, a. New order: c, a; b squashed into a; reword c.
    let items = vec![
        TodoItem {
            action: TodoAction::Reword,
            new_message: Some("C, reworded\n\nwith a body".into()),
            commit: cs[2].clone(),
        },
        TodoItem::pick(cs[0].clone()),
        TodoItem {
            action: TodoAction::Squash,
            new_message: None,
            commit: cs[1].clone(),
        },
    ];
    repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
        .wait()
        .unwrap();
    assert_eq!(repo.in_progress().wait().unwrap(), None);
    assert_eq!(subjects(&dir), ["add a", "C, reworded", "base"]);
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%B"]).trim(),
        "add a\n\nadd b"
    );
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%B", "HEAD~1"]).trim(),
        "C, reworded\n\nwith a body"
    );
    // Drop and fixup.
    let cs = range(&repo, &ids[0]);
    let items = vec![
        TodoItem::pick(cs[0].clone()),
        TodoItem {
            action: TodoAction::Fixup,
            new_message: None,
            commit: cs[1].clone(),
        },
    ];
    repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
        .wait()
        .unwrap();
    assert_eq!(subjects(&dir), ["C, reworded", "base"]);
    assert!(dir.join("a.txt").exists() && dir.join("b.txt").exists());
    let cs = range(&repo, &ids[0]);
    let mut items: Vec<TodoItem> = cs.into_iter().map(TodoItem::pick).collect();
    items[0].action = TodoAction::Drop;
    assert!(
        repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
            .wait()
            .is_err(),
        "dropping everything is refused"
    );
}

#[test]
fn rewords_an_older_commit_and_moves_one_and_undo_takes_it_back() {
    let (_tmp, dir, repo, exe, ids) = setup();
    let before = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    let cs = range(&repo, &ids[0]);
    let items = shortcuts::reword(&cs, &ids[1], "add a (better)");
    repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
        .wait()
        .unwrap();
    assert_eq!(subjects(&dir), ["add c", "add b", "add a (better)", "base"]);
    // The whole rebase is one undo.
    let plan = crate::git::reflog::plan(&repo.reflog().wait().unwrap()).unwrap();
    repo.run_undo(&plan.action, "undo").wait().unwrap();
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]).trim(), before);

    let cs = range(&repo, &ids[0]);
    let items = shortcuts::move_one(&cs, &ids[3], false).unwrap();
    repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
        .wait()
        .unwrap();
    assert_eq!(subjects(&dir), ["add b", "add c", "add a", "base"]);
}

#[test]
fn rewords_the_root_and_squashes_a_range() {
    let (_tmp, dir, repo, exe, ids) = setup();
    let all = repo.rebase_range(&Base::Root).wait().unwrap().unwrap();
    assert_eq!(all.commits.len(), 4);
    assert!(!all.pushed);
    let sel = vec![ids[1].clone(), ids[2].clone()];
    let msg = shortcuts::squash_message(&all.commits, &sel);
    let items = shortcuts::squash(&all.commits, &sel, &msg).unwrap();
    let items: Vec<TodoItem> = items
        .into_iter()
        .map(|mut i| {
            if i.commit.id == ids[0] {
                i.action = TodoAction::Reword;
                i.new_message = Some("the root".into());
            }
            i
        })
        .collect();
    repo.interactive_rebase(&Base::Root, &items, &exe, false)
        .wait()
        .unwrap();
    assert_eq!(subjects(&dir), ["add c", "add a", "the root"]);
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%B", "HEAD~1"]).trim(),
        "add a\n\nadd b"
    );
}

#[test]
fn edit_stops_and_a_conflict_continues_or_aborts() {
    let (_tmp, dir, repo, exe, ids) = setup();
    // Edit stops on the commit, then continue finishes.
    let cs = range(&repo, &ids[0]);
    let mut items: Vec<TodoItem> = cs.into_iter().map(TodoItem::pick).collect();
    items[1].action = TodoAction::Edit;
    repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, false)
        .wait()
        .unwrap();
    assert_eq!(repo.in_progress().wait().unwrap(), Some(InProgress::Rebase));
    let at = repo.state_paths().wait().unwrap().rebase.unwrap();
    assert_eq!(
        (at.step, at.total),
        (2, 3),
        "stopped on the second of three: {at:?}"
    );
    assert_eq!(at.subject.as_deref(), Some("add b"));
    assert!(at.branch.is_some());
    repo.continue_op(InProgress::Rebase).wait().unwrap();
    assert_eq!(repo.state_paths().wait().unwrap().rebase, None);
    assert_eq!(repo.in_progress().wait().unwrap(), None);
    assert_eq!(subjects(&dir), ["add c", "add b", "add a", "base"]);

    // Two commits editing the same line, swapped: a conflict.
    std::fs::write(dir.join("a.txt"), "a2\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "a2"]);
    std::fs::write(dir.join("a.txt"), "a3\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "a3"]);
    let before = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    let base = ids[3].clone();
    let cs = range(&repo, &base);
    let swapped = shortcuts::move_one(&cs, &cs[0].id, true).unwrap();
    assert!(
        repo.interactive_rebase(&Base::Commit(base.clone()), &swapped, &exe, false)
            .wait()
            .is_err()
    );
    assert_eq!(repo.in_progress().wait().unwrap(), Some(InProgress::Rebase));
    repo.abort_op(InProgress::Rebase).wait().unwrap();
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]).trim(), before);

    // Again, resolved and continued (the continue keeps git's message, no editor).
    assert!(
        repo.interactive_rebase(&Base::Commit(base), &swapped, &exe, false)
            .wait()
            .is_err()
    );
    let mut round = 0;
    while repo.in_progress().wait().unwrap().is_some() && round < 4 {
        round += 1;
        std::fs::write(dir.join("a.txt"), format!("resolved {round}\n")).unwrap();
        git(&dir, &["add", "--", "a.txt"]);
        let _ = repo.continue_op(InProgress::Rebase).wait();
    }
    assert_eq!(repo.in_progress().wait().unwrap(), None);
    assert_eq!(subjects(&dir)[..2], ["a2", "a3"]);
    assert_eq!(subjects(&dir)[..2], ["a2", "a3"]);
}

#[test]
fn refuses_merges_and_bases_off_the_branch_and_autostashes() {
    let (_tmp, dir, repo, exe, ids) = setup();
    git(&dir, &["switch", "-q", "-c", "side", &ids[1]]);
    std::fs::write(dir.join("s.txt"), "s\n").unwrap();
    git(&dir, &["add", "--", "s.txt"]);
    git(&dir, &["commit", "-q", "-m", "side"]);
    let side = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    git(&dir, &["switch", "-q", "main"]);
    assert_eq!(
        repo.rebase_range(&Base::Commit(side.clone()))
            .wait()
            .unwrap()
            .unwrap_err(),
        RangeProblem::NotOnBranch
    );
    // Onto another branch: only this branch's own commits, replayed on the other.
    git(&dir, &["switch", "-q", "side"]);
    let onto = repo
        .rebase_range(&Base::Onto("main".into()))
        .wait()
        .unwrap()
        .unwrap();
    assert_eq!(onto.commits.len(), 1);
    let items: Vec<TodoItem> = onto.commits.into_iter().map(TodoItem::pick).collect();
    repo.interactive_rebase(&Base::Onto("main".into()), &items, &exe, false)
        .wait()
        .unwrap();
    assert_eq!(subjects(&dir)[..2], ["side", "add c"]);
    git(&dir, &["switch", "-q", "main"]);

    git(&dir, &["merge", "-q", "--no-ff", "--no-edit", "side"]);
    let over = repo
        .rebase_range(&Base::Commit(ids[0].clone()))
        .wait()
        .unwrap()
        .unwrap();
    assert_eq!(over.merges, 1, "the merge is counted, not listed");
    assert!(over.commits.iter().all(|c| !c.subject.starts_with("Merge")));
    let head = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
    assert_eq!(
        repo.rebase_range(&Base::Commit(head))
            .wait()
            .unwrap()
            .unwrap_err(),
        RangeProblem::Nothing
    );

    // Uncommitted work is set aside and put back.
    git(&dir, &["reset", "-q", "--hard", &ids[3]]);
    std::fs::write(dir.join("a.txt"), "dirty\n").unwrap();
    let cs = range(&repo, &ids[0]);
    let items = shortcuts::reword(&cs, &ids[2], "b!");
    repo.interactive_rebase(&Base::Commit(ids[0].clone()), &items, &exe, true)
        .wait()
        .unwrap();
    assert_eq!(subjects(&dir)[1], "b!");
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "dirty\n"
    );
}
