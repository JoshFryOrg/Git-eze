//! Tests of the open repository's state.

use super::*;
use crate::git::CommandLog;
use crate::git::Wait;

pub(super) fn commit(id: &str, parents: &[&str]) -> Commit {
    Commit {
        id: id.repeat(40),
        parents: parents.iter().map(|p| p.repeat(40)).collect(),
        author_name: "A".into(),
        author_email: "a@x".into(),
        author_time: 0,
        subject: id.into(),
    }
}

pub(super) fn state() -> RepoState {
    let log = CommandLog::default();
    RepoState::new(Repo {
        root: ".".into(),
        git: crate::git::Runner::new("git", ".", log),
        bare: false,
        format: Default::default(),
        abbrev: 7,
    })
}

#[test]
fn the_list_spans_the_counted_history_until_the_last_page() {
    let mut s = state();
    s.reset_graph(vec![commit("a", &["b"]), commit("b", &[])], PAGE);
    assert_eq!(s.row_count(), 3, "no total yet: the loaded rows");
    s.total = Some(5_000);
    assert_eq!(s.row_count(), 5_001, "sized to the whole history");
    s.append_page(vec![], 0);
    assert_eq!(s.row_count(), 3, "the last page: exactly what was listed");
}

#[test]
fn a_branch_catches_up_only_straight_ahead() {
    let mut s = state();
    // d (develop) merges b, which sits on a (main); x (side) parted at the root.
    s.reset_graph(
        vec![
            commit("d", &["a", "b"]),
            commit("b", &["a"]),
            commit("x", &["r"]),
            commit("a", &["r"]),
            commit("r", &[]),
        ],
        PAGE,
    );
    s.remotes = vec!["origin".into()];
    let r = |kind, name: &str, at: &str| Ref {
        kind,
        name: name.into(),
        target: at.repeat(40),
        is_head: name == "main",
        upstream: None,
        ahead: 0,
        behind: 0,
        gone: false,
    };
    let remote = || RefKind::Remote;
    s.refs = vec![
        r(RefKind::Branch, "main", "a"),
        r(RefKind::Branch, "develop", "d"),
        r(RefKind::Branch, "side", "x"),
        r(RefKind::Branch, "old", "r"),
        r(remote(), "origin/main", "b"),
        r(RefKind::Tag, "v1", "d"),
    ];
    let to = |i: usize| s.catch_up_target(&s.refs[i]).map(|t| t.name.as_str());
    assert_eq!(to(1), Some("develop"), "through a merge's parents");
    assert_eq!(to(2), None, "parted");
    assert_eq!(to(3), None, "behind the current branch");
    assert_eq!(to(4), Some("origin/main"));
    assert_eq!(to(0), Some("origin/main"), "itself, tracked or not");
    assert_eq!(to(5), None, "a tag is not a branch");
    s.refs[4].target = "a".repeat(40);
    assert_eq!(s.catch_up_target(&s.refs[0]), None, "up to date");

    // The others, while `main` is checked out.
    let to = |s: &RepoState, i: usize| -> Vec<String> {
        let ahead = s.ahead_of_other(&s.refs[i]);
        ahead.iter().map(|t| t.name.clone()).collect()
    };
    assert_eq!(to(&s, 3), ["main"], "behind the current branch");
    assert!(to(&s, 0).is_empty(), "the current branch itself");
    assert!(to(&s, 1).is_empty(), "ahead of it");
    assert!(to(&s, 2).is_empty(), "parted");
    s.refs.push(r(remote(), "origin/old", "b"));
    assert_eq!(
        to(&s, 3),
        ["origin/old", "main"],
        "its copy on the remote too"
    );
    s.refs[6].target = "a".repeat(40);
    assert_eq!(to(&s, 3), ["main"], "one item when both are one commit");
    // A followed branch goes by git's own count, loaded or not.
    s.refs[6].target = "f".repeat(40);
    s.refs[3].upstream = Some("origin/old".into());
    (s.refs[3].behind, s.refs[3].ahead) = (400, 0);
    assert_eq!(to(&s, 3), ["origin/old", "main"]);
    s.refs[3].ahead = 1;
    assert_eq!(to(&s, 3), ["main"]);
}

#[test]
fn a_message_can_be_edited_on_the_branch_and_above_its_merges() {
    // d, c on main; m merges x into a; y is somebody else's.
    let list = [
        commit("y", &["r"]),
        commit("d", &["c"]),
        commit("c", &["m"]),
        commit("m", &["a", "x"]),
        commit("x", &["r"]),
        commit("a", &["r"]),
        commit("r", &[]),
    ];
    let id = |c: &str| c.repeat(40);
    let ask = |head: &str, c: &str| reword_block(&list, &id(head), &id(c));
    assert_eq!(ask("d", "d"), None);
    assert_eq!(ask("d", "c"), None);
    assert_eq!(ask("m", "m"), None, "the newest is amended, merge or not");
    assert_eq!(ask("d", "m"), Some(RewordBlock::Merges));
    assert_eq!(ask("d", "a"), Some(RewordBlock::Merges));
    assert_eq!(ask("d", "y"), Some(RewordBlock::NotOnBranch));
    assert_eq!(ask("c", "d"), Some(RewordBlock::NotOnBranch));
}

/// A line of `n` commits, newest first, each the parent of the one before.
fn line(from: usize, n: usize) -> Vec<Commit> {
    (from..from + n)
        .map(|i| commit(&format!("c{i}"), &[format!("c{}", i + 1).as_str()]))
        .collect()
}

#[test]
fn a_refresh_keeps_the_rows_below_its_page() {
    let mut s = state();
    s.reset_graph(line(0, PAGE), PAGE);
    s.append_page(line(PAGE, PAGE), PAGE);
    let deep = s.rows[1_500].clone();
    // Two new commits on top: the page now ends two commits higher.
    let mut page = line(0, PAGE - 2);
    page.insert(0, commit("n1", &["n2"]));
    page.insert(1, commit("n2", &["c0"]));
    s.refresh_graph(page, PAGE);
    assert_eq!(s.commits.len(), 2 * PAGE + 2, "the second page is kept");
    assert_eq!(s.commits[0].subject, "n1");
    assert_eq!(s.commits[1_502].subject, "c1500");
    assert_eq!(s.rows[1_502], deep, "kept rows stand as drawn");
    assert!(s.more);
    assert_eq!(
        s.listed,
        2 * PAGE + 2,
        "the next page starts after the kept rows"
    );
}

/// Hiding a branch can drop commits deep below the page while the page itself is the same:
/// the kept rows would bring them back, so a changed walk starts again from the page.
#[test]
fn a_changed_walk_starts_again_from_the_page() {
    let mut s = state();
    s.reset_graph(line(0, PAGE), PAGE);
    s.append_page(line(PAGE, PAGE), PAGE);
    s.walk.hide = vec!["refs/heads/old".into()];
    let mut page = line(0, PAGE - 2);
    page.insert(0, commit("n1", &["n2"]));
    page.insert(1, commit("n2", &["c0"]));
    s.refresh_graph(page.clone(), PAGE);
    assert_eq!(s.commits.len(), PAGE, "the old tail is dropped");
    // The same walk again keeps the tail once more is loaded.
    s.append_page(line(PAGE - 2, PAGE), PAGE);
    s.refresh_graph(page, PAGE);
    assert!(
        s.commits.len() > PAGE,
        "an unchanged walk keeps the rows below"
    );
}

#[test]
fn a_rewritten_history_starts_again_from_the_page() {
    let mut s = state();
    s.reset_graph(line(0, PAGE), PAGE);
    s.append_page(line(PAGE, PAGE), PAGE);
    s.refresh_graph(line(10_000, PAGE), PAGE);
    assert_eq!(s.commits.len(), PAGE, "nothing matched: only the page");
    assert_eq!(s.listed, PAGE);
}

#[test]
fn a_page_repeating_the_kept_rows_drops_the_repeats() {
    let mut s = state();
    s.reset_graph(line(0, PAGE), PAGE);
    s.append_page(line(PAGE - 3, 10), 10);
    assert_eq!(s.commits.len(), PAGE + 7);
    assert_eq!(s.commits[PAGE].subject, format!("c{PAGE}"));
}

/// The graph's long history end to end on a real repository with more than one page:
/// the counted total sizes the list, rows past the first page are placeholders, and
/// scrolling to the end asks for and loads the last page (the calls `Tab::refresh` and
/// `Tab::load_more` make).
#[test]
fn a_long_history_is_counted_shown_as_placeholders_and_paged_in() {
    use crate::git::repo::testutil::{init, user_repo};
    use std::io::Write;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("long");
    std::fs::create_dir(&dir).unwrap();
    init(&dir);
    let n = PAGE + 57;
    let mut stream = String::new();
    for i in 1..=n {
        let msg = format!("c{i}");
        stream.push_str(&format!(
            "commit refs/heads/main\nmark :{i}\ncommitter T <t@x> {} +0000\ndata {}\n{msg}\n",
            1_700_000_000 + i,
            msg.len()
        ));
        if i > 1 {
            stream.push_str(&format!("from :{}\n", i - 1));
        }
        stream.push('\n');
    }
    let mut child = std::process::Command::new("git")
        .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
        .args(["fast-import", "--quiet"])
        .current_dir(&dir)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    let counted = crate::git::repo::testutil::git(&dir, &["rev-list", "--count", "--all"]);
    let counted: usize = counted.trim().parse().unwrap();
    assert_eq!(counted, n);

    let repo = user_repo(&dir);
    let walk = crate::git::log::Walk::default();
    let mut s = RepoState::new(repo.clone());
    let (commits, listed) = repo.graph_page(&walk, 0, PAGE, &[]).wait().unwrap();
    assert_eq!(listed, PAGE, "a full first page");
    s.reset_graph(commits, listed);
    assert!(s.more);
    s.total = Some(repo.graph_total(&walk, &[]).wait().unwrap());
    assert_eq!(
        s.row_count(),
        counted + 1,
        "the working tree, then every commit"
    );
    assert!(!s.is_placeholder(PAGE), "the last loaded row is real");
    assert!(s.is_placeholder(PAGE + 1), "beyond the page: a placeholder");
    assert!(s.is_placeholder(counted));
    assert!(!s.wants_page(100), "the top of the list asks for nothing");
    // Dragged to the end: the visible range ends at the row count.
    assert!(s.wants_page(s.row_count()));
    let (commits, listed) = repo.graph_page(&walk, s.listed, PAGE, &[]).wait().unwrap();
    assert_eq!(listed, 57);
    s.append_page(commits, listed);
    assert!(!s.more, "the last page");
    assert_eq!(s.row_count(), counted + 1);
    assert!(!s.is_placeholder(counted), "the last row is now read");
    assert_eq!(s.commits.last().unwrap().subject, "c1");
}

#[test]
fn the_commit_graph_is_written_once_and_only_when_allowed() {
    let mut s = state();
    assert!(
        !s.should_speed_up(true, false),
        "the setting off means no run"
    );
    assert!(
        !s.should_speed_up(false, true),
        "a fast first page needs nothing"
    );
    assert!(s.should_speed_up(true, true));
    s.speedup = Speedup::Running;
    assert!(!s.should_speed_up(true, true), "never twice at once");
    s.speedup = Speedup::Failed("no".into());
    assert!(!s.should_speed_up(true, true), "a failure is not retried");
}

#[test]
fn selection_moves_between_working_tree_and_commits() {
    let mut s = state();
    s.reset_graph(vec![commit("b", &["a"]), commit("a", &[])], 2);
    assert!(!s.more, "a short page means the end");
    s.move_selection(1);
    assert_eq!(s.selection, Selection::Commit(0));
    s.move_selection(5);
    assert_eq!(s.selection, Selection::Commit(1));
    s.move_selection(-9);
    assert_eq!(s.selection, Selection::WorkingTree);
    assert_eq!(s.rows.len(), 2);
}

#[test]
fn a_pinned_branch_keeps_lane_0() {
    use crate::git::refs::{Ref, RefKind};
    let mut s = state();
    // x is the newest tip; main (a's line) is pinned.
    let commits = || vec![commit("x", &["a"]), commit("b", &["a"]), commit("a", &[])];
    s.refs = vec![Ref {
        kind: RefKind::Branch,
        name: "main".into(),
        target: "b".repeat(40),
        is_head: false,
        upstream: None,
        ahead: 0,
        behind: 0,
        gone: false,
    }];
    s.reset_graph(commits(), 3);
    assert_eq!(s.rows[1].column, 1, "unpinned: b is pushed right");
    s.pinned_branch = Some("refs/heads/main".into());
    assert_eq!(s.pinned_tip(), Some("b".repeat(40)));
    let tip = s.pinned_tip();
    s.take_layout(tip.clone(), lay_out(&s.commits, tip, &[]));
    assert_eq!(
        s.rows.iter().map(|r| r.column).collect::<Vec<_>>(),
        [1, 0, 0]
    );
    s.reset_graph(commits(), 3);
    assert_eq!(s.rows[1].column, 0, "a refresh keeps the pin");
    s.pinned_branch = Some("refs/heads/gone".into());
    assert_eq!(s.pinned_tip(), None);
    // With no pin, the checked-out branch runs where the history puts it.
    s.pinned_branch = None;
    s.refs[0].is_head = true;
    assert_eq!(s.pinned_tip(), None);
    s.reset_graph(commits(), 3);
    assert_eq!(s.rows[1].column, 1);
}

pub(super) fn branch(name: &str, target: &str, head: bool) -> Ref {
    Ref {
        kind: RefKind::Branch,
        name: name.into(),
        target: target.into(),
        is_head: head,
        upstream: None,
        ahead: 0,
        behind: 0,
        gone: false,
    }
}

#[test]
fn a_switch_shows_at_once_and_is_put_back_when_git_refuses() {
    let mut s = state();
    s.status = Some(Status {
        branch: crate::git::status::BranchInfo {
            oid: Some("a1".into()),
            head: Some("main".into()),
            ..Default::default()
        },
        ..Default::default()
    });
    s.set_refs(
        vec![branch("main", "a1", true), branch("topic", "b2", false)],
        Vec::new(),
    );
    let backup = s.show_switch("topic").expect("known branch");
    let st = s.status.as_ref().expect("status kept, never blanked");
    assert_eq!(st.branch.head.as_deref(), Some("topic"));
    assert_eq!(st.branch.oid.as_deref(), Some("b2"));
    assert!(s.refs.iter().any(|r| r.name == "topic" && r.is_head));
    assert!(s.refs.iter().any(|r| r.name == "main" && !r.is_head));
    assert!(s.refs_by_target["b2"][0].is_head);
    s.undo_switch(backup);
    let st = s.status.as_ref().expect("status kept");
    assert_eq!(st.branch.head.as_deref(), Some("main"));
    assert!(s.refs_by_target["a1"][0].is_head);
    assert!(s.show_switch("nowhere").is_none());
}
