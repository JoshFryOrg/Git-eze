use super::*;
use crate::git::Wait;
use crate::git::history::InProgress;
use crate::git::repo::testutil::{git, init, user_repo};
use std::path::Path;

// `git ls-files -u -z` captured from a modify/delete and a both-modified conflict.
const LS_FILES: &[u8] = b"100644 1111111111111111111111111111111111111111 1\tgone.txt\0\
100644 3333333333333333333333333333333333333333 3\tgone.txt\0\
100644 4444444444444444444444444444444444444444 1\tsrc/a b.txt\0\
100644 5555555555555555555555555555555555555555 2\tsrc/a b.txt\0\
100755 6666666666666666666666666666666666666666 3\tsrc/a b.txt\0\
160000 7777777777777777777777777777777777777777 2\tsub\0\
160000 8888888888888888888888888888888888888888 3\tsub\0";

#[test]
fn parses_ls_files_unmerged_and_classifies() {
    let u = parse_unmerged(LS_FILES).unwrap();
    assert_eq!(u.len(), 3);
    assert_eq!(u[0].path, "gone.txt");
    assert!(u[0].ours.is_none() && u[0].base.is_some() && u[0].theirs.is_some());
    assert_eq!(classify(&u[0], false), ConflictKind::DeletedByUs);
    assert_eq!(u[1].path, "src/a b.txt");
    assert_eq!(u[1].theirs.as_ref().unwrap().mode, "100755");
    assert_eq!(classify(&u[1], false), ConflictKind::Text);
    assert_eq!(classify(&u[1], true), ConflictKind::Binary);
    assert_eq!(classify(&u[2], false), ConflictKind::Submodule);
    let only = |ours: bool, base: bool| Unmerged {
        path: "x".into(),
        base: base.then(|| u[0].base.clone().unwrap()),
        ours: ours.then(|| u[0].base.clone().unwrap()),
        theirs: (!ours).then(|| u[0].base.clone().unwrap()),
    };
    assert_eq!(
        classify(&only(true, true), false),
        ConflictKind::DeletedByThem
    );
    assert_eq!(classify(&only(true, false), false), ConflictKind::AddedByUs);
    assert_eq!(
        classify(&only(false, false), false),
        ConflictKind::AddedByThem
    );
    let both_gone = Unmerged {
        base: u[0].base.clone(),
        ..Default::default()
    };
    assert_eq!(classify(&both_gone, false), ConflictKind::BothDeleted);
    assert!(parse_unmerged(b"100644 abc\tx\0").is_err());
    assert!(parse_unmerged(b"").unwrap().is_empty());
}

#[test]
fn reads_the_marker_size_attribute() {
    assert_eq!(
        parse_marker_size(b"a.txt\0conflict-marker-size\0unspecified\0"),
        7
    );
    assert_eq!(
        parse_marker_size(b"a.txt\0conflict-marker-size\x0032\0"),
        32
    );
    assert_eq!(parse_marker_size(b""), 7);
}

const MERGE: &[u8] = b"top\n<<<<<<< HEAD\nours 1\nours 2\n=======\ntheirs\n>>>>>>> feature\nmid\n<<<<<<< HEAD\nA\n=======\nB\n>>>>>>> feature\nend";

#[test]
fn parses_hunks_and_renders_back_exactly() {
    let doc = Doc::parse(MERGE, 7);
    assert_eq!(doc.conflicts(), 2);
    assert_eq!(doc.render(), MERGE);
    let h = doc.hunks().next().unwrap();
    assert_eq!(h.ours_label, "HEAD");
    assert_eq!(h.theirs_label, "feature");
    assert_eq!(h.ours, b"ours 1\nours 2\n");
    assert_eq!(h.theirs, b"theirs\n");
    assert!(h.base.is_none());
    assert_eq!(doc.starts(View::Merged), vec![1, 8]);
    assert_eq!(doc.starts(View::Ours), vec![1, 4]);
    assert_eq!(doc.starts(View::Theirs), vec![1, 3]);
    assert_eq!(doc.regions()[0], (1..2, Region::Marker));
    assert_eq!(doc.regions()[1], (2..4, Region::Ours));
}

#[test]
fn takes_ours_theirs_and_both_with_exact_bytes() {
    let take = |ix: usize, c: Choice| {
        let mut d = Doc::parse(MERGE, 7);
        d.resolve(ix, c);
        d.render()
    };
    let rest = b"mid\n<<<<<<< HEAD\nA\n=======\nB\n>>>>>>> feature\nend";
    assert_eq!(
        take(0, Choice::Ours),
        [&b"top\nours 1\nours 2\n"[..], rest].concat()
    );
    assert_eq!(
        take(0, Choice::Theirs),
        [&b"top\ntheirs\n"[..], rest].concat()
    );
    assert_eq!(
        take(0, Choice::OursThenTheirs),
        [&b"top\nours 1\nours 2\ntheirs\n"[..], rest].concat()
    );
    assert_eq!(
        take(0, Choice::TheirsThenOurs),
        [&b"top\ntheirs\nours 1\nours 2\n"[..], rest].concat()
    );
    let mut d = Doc::parse(MERGE, 7);
    d.resolve(1, Choice::Theirs);
    d.resolve(0, Choice::Ours);
    assert_eq!(d.conflicts(), 0);
    assert_eq!(d.render(), b"top\nours 1\nours 2\nmid\nB\nend");
    let mut d = Doc::parse(MERGE, 7);
    d.resolve(0, Choice::Ours);
    d.resolve(0, Choice::Ours);
    assert_eq!(d.render(), Doc::parse(MERGE, 7).render_as(View::Ours));
}

#[test]
fn reads_diff3_and_zdiff3_bases() {
    let text = b"<<<<<<< HEAD\nx\n||||||| base\nold\n=======\ny\n>>>>>>> other\n";
    let doc = Doc::parse(text, 7);
    let h = doc.hunks().next().unwrap();
    assert_eq!(h.base.as_deref(), Some(&b"old\n"[..]));
    assert_eq!(
        (h.ours.as_slice(), h.theirs.as_slice()),
        (&b"x\n"[..], &b"y\n"[..])
    );
    assert_eq!(doc.render(), text);
    assert!(doc.regions().iter().any(|r| r.1 == Region::Base));
    // An empty base (zdiff3 with both sides adding).
    let z = b"<<<<<<< HEAD\nx\n||||||| merged common ancestors\n=======\ny\n>>>>>>> other\n";
    let doc = Doc::parse(z, 7);
    assert_eq!(doc.hunks().next().unwrap().base.as_deref(), Some(&b""[..]));
}

#[test]
fn text_that_only_looks_like_markers_is_kept() {
    // Longer markers, a marker inside a side, a separator outside a conflict, and an
    // unterminated conflict are all plain text.
    let text = b"<<<<<<<< not a marker\n=======\n<<<<<<< HEAD\n<<<<<<< inner\n=======\nb\n>>>>>>> x\n<<<<<<< open\nnever closed\n";
    let doc = Doc::parse(text, 7);
    assert_eq!(doc.conflicts(), 1);
    assert_eq!(doc.hunks().next().unwrap().ours, b"<<<<<<< inner\n");
    assert_eq!(doc.render(), text);
    // With a longer marker size, the 7-character markers are text.
    let long = b"<<<<<<<<<< HEAD\n=======\na\n==========\nb\n>>>>>>>>>> x\n";
    let doc = Doc::parse(long, 10);
    assert_eq!(doc.hunks().next().unwrap().ours, b"=======\na\n");
}

#[test]
fn keeps_crlf_and_joins_with_the_files_line_ending() {
    let text = b"a\r\n<<<<<<< HEAD\r\nx\r\n=======\r\ny\r\n>>>>>>> t\r\nz\r\n";
    let mut d = Doc::parse(text, 7);
    assert_eq!(d.render(), text);
    d.resolve(0, Choice::OursThenTheirs);
    assert_eq!(d.render(), b"a\r\nx\r\ny\r\nz\r\n");
    // A side without a final line break still gets one before the other side.
    let no_eol = b"<<<<<<< HEAD\r\nx=======\r\ny\r\n>>>>>>> t\r\n";
    let h = Doc::parse(no_eol, 7);
    assert_eq!(h.conflicts(), 0, "the separator must start a line");
    let h = Hunk {
        ours_label: String::new(),
        ours: b"x".to_vec(),
        base: None,
        theirs_label: String::new(),
        theirs: b"y\r\n".to_vec(),
        raw: Vec::new(),
        eol: b"\r\n",
    };
    assert_eq!(h.resolved(Choice::OursThenTheirs), b"x\r\ny\r\n");
}

#[test]
fn a_hand_edit_rewrites_only_the_edited_lines() {
    // Mixed endings: the untouched lines keep theirs, the edited line gets the usual one.
    let master = b"one\r\ntwo\r\nthree\nfour\r\n";
    let shown = to_display(master).unwrap();
    assert_eq!(shown, "one\ntwo\nthree\nfour\n");
    assert_eq!(apply_edit(master, &shown), master);
    let edited = shown.replace("two", "TWO");
    assert_eq!(
        apply_edit(master, &edited),
        b"one\r\nTWO\r\nthree\nfour\r\n"
    );
    let added = shown.replace("four\n", "four\nfive");
    assert_eq!(
        apply_edit(master, &added),
        b"one\r\ntwo\r\nthree\nfour\r\nfive"
    );
    assert_eq!(apply_edit(master, "one\nfour\n"), b"one\r\nfour\r\n");
    assert_eq!(apply_edit(b"", "x\n"), b"x\n");
    assert!(to_display(b"\xff\xfe").is_none());
}

// In temp repos

fn repo_with(dir: &Path, base: &[u8], ours: &[u8], theirs: &[u8]) -> Repo {
    init(dir);
    git(dir, &["config", "core.autocrlf", "false"]);
    let r = user_repo(dir);
    std::fs::write(dir.join("f.txt"), base).unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "base"]);
    git(dir, &["switch", "-qc", "feature"]);
    std::fs::write(dir.join("f.txt"), theirs).unwrap();
    git(dir, &["commit", "-qam", "theirs"]);
    git(dir, &["switch", "-q", "main"]);
    std::fs::write(dir.join("f.txt"), ours).unwrap();
    git(dir, &["commit", "-qam", "ours"]);
    r
}

fn merge(dir: &Path, extra: &[&str]) {
    let mut args = vec!["-c", "core.autocrlf=false"];
    args.extend_from_slice(extra);
    args.extend_from_slice(&["merge", "-q", "feature"]);
    let out = std::process::Command::new("git")
        .env(crate::git::runner::CEILING, crate::git::runner::ceiling())
        .current_dir(dir)
        .args(["-c", "user.name=T", "-c", "user.email=t@e"])
        .args(&args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            dir.parent().unwrap().join("empty-gitconfig"),
        )
        .output()
        .unwrap();
    assert!(!out.status.success(), "the merge should conflict");
}

#[test]
fn resolves_a_crlf_merge_by_hunk_and_continues() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = &tmp.path().join("a repo");
    std::fs::create_dir(dir).unwrap();
    let r = repo_with(
        dir,
        b"keep\r\nline\r\nkeep too\r\n",
        b"keep\r\nours\r\nkeep too\r\n",
        b"keep\r\ntheirs\r\nkeep too\r\n",
    );
    merge(dir, &["-c", "merge.conflictStyle=diff3"]);
    assert_eq!(r.in_progress().wait().unwrap(), Some(InProgress::Merge));
    let c = r.conflict("f.txt").wait().unwrap();
    assert_eq!(c.kind, ConflictKind::Text);
    let bytes = c.worktree.unwrap();
    let mut doc = Doc::parse(&bytes, c.marker_size);
    assert_eq!(doc.conflicts(), 1);
    assert_eq!(
        doc.hunks().next().unwrap().base.as_deref(),
        Some(&b"line\r\n"[..])
    );
    doc.resolve(0, Choice::TheirsThenOurs);
    r.save_resolution("f.txt", &doc.render(), true)
        .wait()
        .unwrap();
    assert_eq!(
        std::fs::read(dir.join("f.txt")).unwrap(),
        b"keep\r\ntheirs\r\nours\r\nkeep too\r\n"
    );
    assert!(r.unmerged().wait().unwrap().is_empty());
    r.continue_op(InProgress::Merge).wait().unwrap();
    assert_eq!(r.in_progress().wait().unwrap(), None);
    assert_eq!(
        git(dir, &["log", "-1", "--format=%P"]).split(' ').count(),
        2
    );
}

#[test]
fn reopening_a_resolution_restores_the_markers() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let r = repo_with(dir, b"a\n", b"ours\n", b"theirs\n");
    merge(dir, &[]);
    r.take_side("f.txt", Side::Ours).wait().unwrap();
    assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"ours\n");
    assert!(r.unmerged().wait().unwrap().is_empty());
    r.reopen_conflict("f.txt").wait().unwrap();
    assert_eq!(r.unmerged().wait().unwrap().len(), 1);
    // git labels the restored markers "ours" and "theirs" rather than the branch names.
    let doc = Doc::parse(&std::fs::read(dir.join("f.txt")).unwrap(), 7);
    let h = doc.hunks().next().expect("markers are back");
    assert_eq!(
        (h.ours.as_slice(), h.theirs.as_slice()),
        (&b"ours\n"[..], &b"theirs\n"[..])
    );
    r.take_side("f.txt", Side::Theirs).wait().unwrap();
    assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"theirs\n");
}

#[test]
fn modify_delete_in_both_directions() {
    for (we_delete, keep) in [(true, true), (true, false), (false, true), (false, false)] {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        init(dir);
        let r = user_repo(dir);
        std::fs::write(dir.join("f.txt"), "a\n").unwrap();
        git(dir, &["add", "."]);
        git(dir, &["commit", "-qm", "base"]);
        git(dir, &["switch", "-qc", "feature"]);
        let change = |dir: &Path, delete: bool| {
            if delete {
                git(dir, &["rm", "-q", "f.txt"]);
                git(dir, &["commit", "-qm", "delete"]);
            } else {
                std::fs::write(dir.join("f.txt"), "changed\n").unwrap();
                git(dir, &["commit", "-qam", "change"]);
            }
        };
        change(dir, !we_delete);
        git(dir, &["switch", "-q", "main"]);
        change(dir, we_delete);
        merge(dir, &[]);
        let c = r.conflict("f.txt").wait().unwrap();
        let want = if we_delete {
            ConflictKind::DeletedByUs
        } else {
            ConflictKind::DeletedByThem
        };
        assert_eq!(c.kind, want);
        if keep {
            r.keep_file("f.txt").wait().unwrap();
            assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"changed\n");
        } else {
            r.delete_file("f.txt").wait().unwrap();
            assert!(!dir.join("f.txt").exists());
        }
        assert!(r.unmerged().wait().unwrap().is_empty());
        r.continue_op(InProgress::Merge).wait().unwrap();
    }
}

#[test]
fn binary_conflict_takes_a_side() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let r = repo_with(dir, b"\0base", b"\0ours", b"\0theirs");
    merge(dir, &[]);
    let c = r.conflict("f.txt").wait().unwrap();
    assert_eq!(c.kind, ConflictKind::Binary);
    r.take_side("f.txt", Side::Theirs).wait().unwrap();
    assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"\0theirs");
    r.continue_op(InProgress::Merge).wait().unwrap();
}

#[test]
fn rename_rename_is_two_one_sided_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    init(dir);
    let r = user_repo(dir);
    std::fs::write(dir.join("old.txt"), "content\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "base"]);
    git(dir, &["switch", "-qc", "feature"]);
    git(dir, &["mv", "old.txt", "theirs.txt"]);
    git(dir, &["commit", "-qm", "rename theirs"]);
    git(dir, &["switch", "-q", "main"]);
    git(dir, &["mv", "old.txt", "ours.txt"]);
    git(dir, &["commit", "-qm", "rename ours"]);
    merge(dir, &[]);
    let kinds: Vec<(String, ConflictKind)> = r
        .unmerged()
        .wait()
        .unwrap()
        .iter()
        .map(|u| (u.path.clone(), classify(u, false)))
        .collect();
    assert!(
        kinds.contains(&("old.txt".into(), ConflictKind::BothDeleted)),
        "{kinds:?}"
    );
    assert!(kinds.contains(&("ours.txt".into(), ConflictKind::AddedByUs)));
    assert!(kinds.contains(&("theirs.txt".into(), ConflictKind::AddedByThem)));
    r.delete_file("old.txt").wait().unwrap();
    r.keep_file("ours.txt").wait().unwrap();
    r.delete_file("theirs.txt").wait().unwrap();
    assert!(r.unmerged().wait().unwrap().is_empty());
    r.continue_op(InProgress::Merge).wait().unwrap();
    assert!(dir.join("ours.txt").exists() && !dir.join("theirs.txt").exists());
}

#[test]
fn submodule_conflict_takes_a_commit() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    init(dir);
    let r = user_repo(dir);
    std::fs::write(dir.join("x"), "x\n").unwrap();
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "base"]);
    let gitlink = |sha: &str| {
        git(
            dir,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{sha},sub"),
            ],
        );
    };
    // Fake gitlink ids of the suite's object format (40 or 64 digits).
    let n = crate::git::repo::testutil::test_format().hex_len();
    let (a, b, c) = ("1".repeat(n), "2".repeat(n), "3".repeat(n));
    let (a, b, c) = (a.as_str(), b.as_str(), c.as_str());
    gitlink(a);
    git(dir, &["commit", "-qm", "sub a"]);
    git(dir, &["switch", "-qc", "feature"]);
    gitlink(b);
    git(dir, &["commit", "-qm", "sub b"]);
    git(dir, &["switch", "-q", "main"]);
    gitlink(c);
    git(dir, &["commit", "-qm", "sub c"]);
    merge(dir, &[]);
    let c2 = r.conflict("sub").wait().unwrap();
    assert_eq!(c2.kind, ConflictKind::Submodule);
    assert_eq!(c2.unmerged.theirs.as_ref().unwrap().oid, b);
    r.take_submodule("sub", b).wait().unwrap();
    assert!(r.unmerged().wait().unwrap().is_empty());
    assert_eq!(
        git(dir, &["ls-files", "-s", "sub"]).split(' ').nth(1),
        Some(b)
    );
}

#[test]
fn resolves_a_rebase_conflict_and_continues() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let r = repo_with(dir, b"a\n", b"ours\n", b"theirs\n");
    git(dir, &["switch", "-q", "feature"]);
    let err = r.rebase_onto("main");
    assert!(err.wait().is_err());
    assert_eq!(r.in_progress().wait().unwrap(), Some(InProgress::Rebase));
    let c = r.conflict("f.txt").wait().unwrap();
    let mut doc = Doc::parse(c.worktree.as_ref().unwrap(), c.marker_size);
    doc.resolve(0, Choice::OursThenTheirs);
    r.save_resolution("f.txt", &doc.render(), true)
        .wait()
        .unwrap();
    r.continue_op(InProgress::Rebase).wait().unwrap();
    assert_eq!(r.in_progress().wait().unwrap(), None);
    assert_eq!(std::fs::read(dir.join("f.txt")).unwrap(), b"ours\ntheirs\n");
    assert_eq!(git(dir, &["log", "-1", "--format=%s"]).trim(), "theirs");
}

#[test]
fn finds_no_merge_tool_unless_configured() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    init(dir);
    let r = user_repo(dir);
    assert_eq!(r.merge_tool().wait().unwrap(), None);
    git(dir, &["config", "merge.tool", "mytool"]);
    assert_eq!(r.merge_tool().wait().unwrap().as_deref(), Some("mytool"));
}
