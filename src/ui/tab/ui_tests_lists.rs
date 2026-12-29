//! UI tests of the lists: whole folders staged, the next version offered, Pull all, what the
//! left panel's menus do to branches not checked out, its filter, and the tabs.

use std::path::Path;

use gpui_kit::TestAppContext;
use gpui_kit::test::TestWindowExt;

use super::branches::{Other, SideItem};
use super::ui_tests::{dialog_open, open_repo, small_repo};
use crate::app::repo_view::Selection;
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::app_state;
use crate::ui::test_harness::Harness;

fn click(h: &Harness, cx: &mut TestAppContext, id: &'static str) {
    h.with(cx, |window, cx| window.click(id, cx));
    h.settle(cx);
}

#[gpui_kit::test]
fn a_folder_is_staged_and_unstaged_from_its_row(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    std::fs::create_dir(dir.join("docs")).unwrap();
    for f in ["docs/one.md", "docs/two.md", "top.txt"] {
        std::fs::write(dir.join(f), "new\n").unwrap();
    }
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| {
        t.tree_view = true;
        t.select(Selection::WorkingTree, cx);
    });
    h.settle(cx);
    let staged = || git(&dir, &["diff", "--cached", "--name-only"]);
    click(&h, cx, "unstaged-folder-action-0");
    assert_eq!(staged(), "docs/one.md\ndocs/two.md\n");
    click(&h, cx, "staged-folder-action-0");
    assert_eq!(staged(), "");
}

#[gpui_kit::test]
fn create_tag_offers_the_next_version(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["tag", "v0.9.0"]);
    git(&dir, &["tag", "v0.10.0"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| {
            t.create_tag_at("HEAD".into(), false, window, cx)
        })
    });
    h.settle(cx);
    h.with(cx, |window, cx| window.press("enter", cx));
    h.settle(cx);
    assert!(!dialog_open(&h, cx));
    assert!(git(&dir, &["tag"]).contains("v0.10.1\n"));
}

/// Pull all moves the repository that can move, leaves the other, and lists both.
#[gpui_kit::test]
fn pull_all_catches_up_and_lists_what_it_left(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let origin = small_repo(tmp.path(), "origin");
    let clone = |name: &str| {
        git(tmp.path(), &["clone", "-q", "origin", name]);
        let top = git(&tmp.path().join(name), &["rev-parse", "--show-toplevel"]);
        Path::new(top.trim()).to_path_buf()
    };
    let (behind, own) = (clone("behind"), clone("own"));
    git(&own, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(&origin, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
    let h = open_repo(cx, &behind, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let paths = vec![behind.clone(), own.clone()];
    cx.update(|cx| {
        app_state::update_settings(cx, move |st| {
            st.repo_sets.insert("team".into(), paths);
        })
    });
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.repo_set_overview("team".into(), window, cx))
    });
    h.settle(cx);
    click(&h, cx, "ws-pull");
    assert_eq!(git(&behind, &["log", "-1", "--format=%s"]), "theirs\n");
    assert_eq!(git(&own, &["log", "-1", "--format=%s"]), "mine\n");
    h.with(cx, |window, _| window.find("ws-pulled-close"));
}

/// A remote is added from the left panel, its branches fetched, and removed again after a
/// question; the user's own branches stay.
#[gpui_kit::test]
fn a_remote_is_added_and_removed_from_the_left_panel(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let server = small_repo(tmp.path(), "server");
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let before = git(&dir, &["branch"]);
    click(&h, cx, "add-remote");
    assert!(dialog_open(&h, cx));
    // The address has the keyboard; "origin" is already offered as the name.
    let address = server.to_str().unwrap().to_string();
    h.with(cx, |window, cx| window.input(&address, cx));
    click(&h, cx, "ask-ok");
    h.settle(cx);
    assert!(!dialog_open(&h, cx));
    assert_eq!(git(&dir, &["remote"]), "origin\n");
    assert!(git(&dir, &["branch", "-r"]).contains("origin/"), "fetched");
    tab.read_with(cx, |t, _| {
        assert_eq!(t.repo.as_ref().unwrap().remotes, ["origin"]);
        assert_eq!(t.op_error, None);
    });
    // Cancel keeps it.
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.ask_remove_remote(window, cx))
    });
    h.settle(cx);
    h.with(cx, |window, cx| window.press("escape", cx));
    h.settle(cx);
    assert_eq!(git(&dir, &["remote"]), "origin\n");
    // With two, the name is asked for, then the question.
    git(&dir, &["remote", "add", "fork", &address]);
    tab.update(cx, |t, cx| t.refresh_soon(cx));
    h.settle(cx);
    h.with(cx, |window, cx| {
        tab.update(cx, |t, cx| t.ask_remove_remote(window, cx))
    });
    h.settle(cx);
    h.with(cx, |window, cx| window.press("enter", cx));
    h.settle(cx);
    assert!(dialog_open(&h, cx), "the question follows the name");
    click(&h, cx, "ask-ok");
    assert!(!dialog_open(&h, cx));
    assert_eq!(git(&dir, &["remote"]).lines().count(), 1, "one was removed");
    assert_eq!(git(&dir, &["branch"]), before);
    tab.read_with(cx, |t, _| {
        assert_eq!(t.repo.as_ref().unwrap().remotes.len(), 1);
    });
}

#[gpui_kit::test]
fn an_alias_replaces_the_folder_name_and_an_empty_one_gives_it_back(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let title = |cx: &mut TestAppContext| tab.read_with(cx, |t, cx| t.tab_title(cx));
    for (typed, shown) in [("Billing", "Billing"), ("", "repo")] {
        h.with(cx, |window, cx| {
            tab.update(cx, |t, cx| t.ask_alias(window, cx))
        });
        h.settle(cx);
        assert!(dialog_open(&h, cx));
        h.with(cx, |window, cx| {
            window.press(crate::ui::test_harness::SELECT_ALL, cx);
            window.press("backspace", cx);
            window.input(typed, cx);
            window.press("enter", cx);
        });
        h.settle(cx);
        assert!(!dialog_open(&h, cx));
        assert_eq!(title(cx), shown);
    }
    assert!(dir.is_dir(), "the folder keeps its name");
}

#[test]
fn stage_items_have_their_own_icons_not_the_tag() {
    use crate::ui::{icons, strings as s};
    assert_eq!(icons::for_menu(s::STAGE_FOLDER.get()), icons::STAGE);
    assert_eq!(icons::for_menu(s::UNSTAGE_FOLDER.get()), icons::UNSTAGE);
    assert_eq!(icons::for_menu(s::CREATE_TAG.get()), icons::TAG);
}

/// The local branch `name` as the open tab lists it.
fn branch(h: &Harness, cx: &mut TestAppContext, name: &str) -> crate::git::refs::Ref {
    h.tab(cx, 0).read_with(cx, |t, _| {
        let refs = &t.repo.as_ref().unwrap().refs;
        let found = refs.iter().find(|r| r.name == name);
        found.expect("the branch is listed").clone()
    })
}

/// While on `main`, a branch behind it offers to catch up from its own menu, and does; one with
/// work of its own offers a merge instead, and one open in another worktree neither.
#[gpui_kit::test]
fn another_branch_catches_up_from_its_menu(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["branch", "develop"]);
    git(&dir, &["branch", "held"]);
    git(&dir, &["worktree", "add", "-q", "../held", "held"]);
    git(&dir, &["checkout", "-q", "-b", "own"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(&dir, &["checkout", "-q", "main"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "ahead"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let offered = |cx: &mut TestAppContext, name: &str| {
        let r = branch(&h, cx, name);
        tab.read_with(cx, |t, _| t.other_branch_actions(&r))
    };
    let catch_up = Other::CatchUp {
        name: "main".into(),
        full: "refs/heads/main".into(),
    };
    assert_eq!(offered(cx, "develop"), std::slice::from_ref(&catch_up));
    let merge = Other::MergeCurrent {
        current: "main".into(),
    };
    assert_eq!(offered(cx, "own"), [merge]);
    assert_eq!(offered(cx, "held"), []);
    assert_eq!(offered(cx, "main"), []);
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.run_other("develop".into(), catch_up, w, cx))
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| assert_eq!(t.op_error, None));
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s", "develop"]),
        "ahead\n"
    );
    assert_eq!(git(&dir, &["branch", "--show-current"]), "main\n");
    assert_eq!(offered(cx, "develop"), [], "nothing left to do");
}

/// A branch not checked out is pushed from its menu, and a tag taken off the server alone.
#[gpui_kit::test]
fn another_branch_is_pushed_and_a_tag_leaves_the_server(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    let server = tmp.path().join("server.git");
    git(&dir, &["init", "-q", "--bare", "../server.git"]);
    git(&dir, &["remote", "add", "origin", "../server.git"]);
    git(&dir, &["branch", "develop"]);
    git(&dir, &["tag", "v1"]);
    git(&dir, &["push", "-q", "origin", "main", "v1"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let r = branch(&h, cx, "develop");
    tab.read_with(cx, |t, _| {
        assert_eq!(t.other_branch_actions(&r), [Other::Push])
    });
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| {
            t.run_other("develop".into(), Other::Push, w, cx)
        })
    });
    h.settle(cx);
    assert!(git(&server, &["branch"]).contains("develop"));
    let r = branch(&h, cx, "develop");
    tab.read_with(cx, |t, _| assert_eq!(t.other_branch_actions(&r), []));
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.delete_remote_tag("v1".into(), w, cx))
    });
    h.settle(cx);
    assert_eq!(git(&server, &["tag"]), "v1\n", "it asks first");
    click(&h, cx, "ask-ok");
    h.settle(cx);
    assert_eq!(git(&server, &["tag"]), "");
    assert_eq!(git(&dir, &["tag"]), "v1\n");
}

/// The box above the left panel lists only what holds the words typed, in closed folders and
/// sections too; Escape shows everything again.
#[gpui_kit::test]
fn typing_above_the_left_panel_filters_branches_and_tags(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    for b in ["fix/login", "fix/logout", "feat/pay"] {
        git(&dir, &["branch", b]);
    }
    git(&dir, &["tag", "login-v1"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let names = |cx: &mut TestAppContext| -> Vec<String> {
        tab.read_with(cx, |t, cx| {
            let refs = &t.repo.as_ref().unwrap().refs;
            let items = t.side_items(cx).into_iter();
            items
                .filter_map(|i| match i {
                    SideItem::Branch { at, .. } | SideItem::Tag { at, .. } => {
                        Some(refs[at].name.clone())
                    }
                    _ => None,
                })
                .collect()
        })
    };
    let all = names(cx);
    assert_eq!(all.len(), 5);
    tab.update(cx, |t, _| {
        t.closed_folders.insert("local:fix".into());
        t.collapsed.insert("tags".into());
    });
    h.with(cx, |w, cx| w.press("secondary-alt-f", cx));
    h.with(cx, |w, cx| w.input("LOGIN", cx));
    h.settle(cx);
    assert_eq!(names(cx), ["fix/login", "login-v1"]);
    h.with(cx, |w, cx| w.input("zzz", cx));
    h.settle(cx);
    let only = tab.read_with(cx, |t, cx| t.side_items(cx));
    assert_eq!(only, [SideItem::NoMatch]);
    h.with(cx, |w, cx| w.press("escape", cx));
    h.settle(cx);
    assert_eq!(
        names(cx),
        ["feat/pay", "main"],
        "what was closed is closed again"
    );
    tab.update(cx, |t, _| {
        t.closed_folders.clear();
        t.collapsed.clear();
    });
    assert_eq!(names(cx), all);
}

/// A remote's address changes from its menu, and its branches are read from there.
#[gpui_kit::test]
fn a_remotes_address_is_changed(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let server = small_repo(tmp.path(), "server");
    git(&server, &["branch", "theirs"]);
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["remote", "add", "origin", "../nowhere"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.ask_remote_address("origin".into(), w, cx))
    });
    h.settle(cx);
    let address = server.to_str().unwrap().to_string();
    h.with(cx, |w, cx| {
        w.press("secondary-a", cx);
        w.input(&address, cx)
    });
    click(&h, cx, "ask-ok");
    h.settle(cx);
    assert_eq!(git(&dir, &["remote", "get-url", "origin"]).trim(), address);
    assert!(git(&dir, &["branch", "-r"]).contains("origin/theirs"));
}

/// Close tabs to the right leaves the others; Reopen closed tab brings back the last one closed.
#[gpui_kit::test]
fn tabs_to_the_right_close_and_the_last_closed_reopens(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dirs: Vec<_> = ["a", "b", "c"]
        .map(|n| small_repo(tmp.path(), n))
        .into_iter()
        .collect();
    let h = crate::ui::test_harness::open(cx, dirs.clone(), ThemeChoice::Dark);
    h.settle(cx);
    let roots = |cx: &mut TestAppContext| -> Vec<_> {
        (0..h.tab_count(cx))
            .map(|i| h.tab(cx, i).read_with(cx, |t, _| t.root().unwrap()))
            .collect()
    };
    h.with(cx, |w, cx| {
        h.shell.update(cx, |t, cx| t.close_right(0, w, cx))
    });
    h.settle(cx);
    assert_eq!(roots(cx), dirs[..1]);
    for back in [2, 1] {
        h.with(cx, |w, cx| w.press("secondary-shift-t", cx));
        h.settle(cx);
        assert_eq!(roots(cx).last(), Some(&dirs[back]));
    }
    h.with(cx, |w, cx| w.press("secondary-shift-t", cx));
    h.settle(cx);
    assert_eq!(h.tab_count(cx), 3, "nothing more to bring back");
}

/// The message in the commit's info opens for editing there, every line kept; saving
/// amends the newest commit and leaves staged work out of it.
#[gpui_kit::test]
fn a_message_is_edited_in_place(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["config", "user.name", "T"]);
    git(&dir, &["config", "user.email", "t@e"]);
    let body = "- one\n- two";
    git(
        &dir,
        &["commit", "-q", "--allow-empty", "-m", "old", "-m", body],
    );
    std::fs::write(dir.join("a.txt"), "staged\n").unwrap();
    git(&dir, &["add", "a.txt"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.select(Selection::Commit(0), cx));
    h.settle(cx);
    click(&h, cx, "edit-message");
    let typed = |cx: &mut TestAppContext| {
        tab.read_with(cx, |t, cx| {
            let e = t.message_edit().expect("the boxes are open");
            let (first, rest) = (e.summary.read(cx).value(), e.description.read(cx).value());
            (first.to_string(), rest.to_string())
        })
    };
    assert_eq!(typed(cx), ("old".to_string(), body.to_string()));
    // The keyboard is in the box, and a letter is a letter, not a key of the file list.
    h.with(cx, |w, cx| {
        w.press("end", cx);
        w.input("j", cx)
    });
    assert_eq!(typed(cx).0, "oldj");
    // Looking at another commit keeps what was typed.
    tab.update(cx, |t, cx| t.select(Selection::Commit(1), cx));
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.message_edit().is_none()));
    tab.update(cx, |t, cx| t.select(Selection::Commit(0), cx));
    h.settle(cx);
    assert_eq!(typed(cx).0, "oldj");
    click(&h, cx, "message-save");
    h.settle(cx);
    tab.read_with(cx, |t, _| assert_eq!(t.op_error, None));
    let said = git(&dir, &["log", "-1", "--format=%B"]);
    assert_eq!(said.trim_end(), format!("oldj\n\n{body}"));
    assert_eq!(git(&dir, &["diff", "--cached", "--name-only"]), "a.txt\n");
    assert!(tab.read_with(cx, |t, _| t.message_edits.is_empty()));
}

/// Escape leaves the message as it was; an older commit's opens too, and one that merges stand
/// above does not.
#[gpui_kit::test]
fn an_older_message_opens_and_escape_changes_nothing(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "second"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "third"]);
    let before = git(&dir, &["rev-parse", "HEAD"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.select(Selection::Commit(1), cx));
    h.settle(cx);
    h.with(cx, |w, cx| w.press("f2", cx));
    h.settle(cx);
    h.with(cx, |w, cx| w.input("x", cx));
    assert!(tab.read_with(cx, |t, _| t.message_edit().is_some()));
    h.with(cx, |w, cx| w.press("escape", cx));
    h.settle(cx);
    assert!(tab.read_with(cx, |t, _| t.message_edits.is_empty()));
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), before);

    git(&dir, &["checkout", "-q", "-b", "side", "HEAD~1"]);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "side"]);
    git(&dir, &["checkout", "-q", "main"]);
    git(&dir, &["merge", "-q", "--no-edit", "side"]);
    tab.update(cx, |t, cx| t.refresh_soon(cx));
    h.settle(cx);
    let second = git(&dir, &["rev-parse", "HEAD~2"]).trim().to_string();
    h.with(cx, |w, cx| {
        tab.update(cx, |t, cx| t.edit_commit_message(second, w, cx))
    });
    h.settle(cx);
    tab.read_with(cx, |t, _| {
        assert!(t.message_edits.is_empty());
        assert!(t.op_error.is_some(), "it says why");
    });
}

/// The sort button turns the changed files round, on screen and for the arrows, and is remembered.
#[gpui_kit::test]
fn the_file_list_turns_round(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = small_repo(tmp.path(), "repo");
    for f in ["b.txt", "c.txt"] {
        std::fs::write(dir.join(f), "x").unwrap();
    }
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "files"]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    tab.update(cx, |t, cx| t.select(Selection::Commit(0), cx));
    h.settle(cx);
    let shown = |cx: &mut TestAppContext| -> Vec<String> {
        tab.read_with(cx, |t, _| {
            let rows = t.shown_files.borrow();
            rows.iter().map(|(_, f)| f.path().to_string()).collect()
        })
    };
    assert_eq!(shown(cx), ["b.txt", "c.txt"]);
    click(&h, cx, "file-sort");
    assert_eq!(shown(cx), ["c.txt", "b.txt"]);
    cx.update(|cx| assert!(app_state::settings(cx).files_descending));
    // Shared by the tests of one process: put back.
    click(&h, cx, "file-sort");
    assert_eq!(shown(cx), ["b.txt", "c.txt"]);
}

/// A fork is asked about first, then added beside origin, which stays.
#[gpui_kit::test]
fn a_fork_is_added_beside_origin(cx: &mut TestAppContext) {
    let tmp = tempfile::tempdir().unwrap();
    let mine = small_repo(tmp.path(), "mine");
    let dir = small_repo(tmp.path(), "repo");
    let origin = "https://github.com/o/app.git";
    git(&dir, &["remote", "add", "origin", origin]);
    let h = open_repo(cx, &dir, ThemeChoice::Dark);
    let tab = h.tab(cx, 0);
    let mut fake = crate::forge::fake::FakeForge::new(crate::forge::Capabilities::ALL);
    fake.fork = Some(crate::forge::types::Fork {
        repo: "alice/app".into(),
        https: mine.to_str().unwrap().into(),
        ssh: "git@github.com:alice/app.git".into(),
    });
    let fake = std::sync::Arc::new(fake);
    tab.update(cx, |t, _| t.test_forge = Some(fake.clone()));
    // Signed in, as far as the app knows.
    cx.update(|cx| {
        let root = tab.read(cx).root().unwrap();
        app_state::update_settings(cx, |s| {
            s.update_repo(&root, |p| {
                p.gh_account = Some(crate::app::settings::GhAccount {
                    login: "alice".into(),
                    config_dir: None,
                })
            })
        });
    });
    h.settle(cx);
    h.with(cx, |w, cx| tab.update(cx, |t, cx| t.ask_fork(w, cx)));
    h.settle(cx);
    assert!(!fake.calls().contains(&"fork".to_string()), "it asks first");
    click(&h, cx, "ask-ok");
    h.settle(cx);
    assert_eq!(git(&dir, &["remote"]), "alice\norigin\n");
    assert_eq!(git(&dir, &["remote", "get-url", "origin"]).trim(), origin);
    assert!(git(&dir, &["branch", "-r"]).contains("alice/main"));
}
