//! UI integration tests for saved flows: a person's own and a repository's, from the list to the
//! preview to what is run.

use gpui_kit::component::WindowExt as _;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{Entity, TestAppContext};

use super::Tab;
use super::ui_tests::{dialog_open, open_repo, small_repo};
use crate::app::flows::file::{self, REPO_FILE};
use crate::app::flows::{Flow, Step};
use crate::app::settings::ThemeChoice;
use crate::git::repo::testutil::git;
use crate::ui::strings as s;
use crate::ui::test_harness::Harness;

struct Bed {
    tmp: tempfile::TempDir,
    dir: std::path::PathBuf,
    h: Harness,
    tab: Entity<Tab>,
}

impl Bed {
    fn new(cx: &mut TestAppContext, steps: Vec<Step>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let dir = small_repo(tmp.path(), "repo");
        git(&dir, &["branch", "-M", "trunk"]);
        let own = tmp.path().join("flows.toml");
        if !steps.is_empty() {
            let flow = Flow {
                name: "Release".into(),
                steps,
            };
            file::save_own(&own, &[flow], &file::Loaded::default()).unwrap();
        }
        let h = open_repo(cx, &dir, ThemeChoice::Dark);
        let tab = h.tab(cx, 0);
        cx.update(|cx| tab.update(cx, |t, _| t.test_flows = Some(own)));
        let bed = Self { tmp, dir, h, tab };
        bed.press(cx, crate::ui::keymap::OpenFlows);
        bed
    }

    fn own(&self) -> Vec<Flow> {
        let path = self.tmp.path().join("flows.toml");
        file::load_own(&path).unwrap().flows
    }

    fn press(&self, cx: &mut TestAppContext, action: impl gpui_kit::Action) {
        self.h
            .with(cx, |w, cx| w.dispatch_action(Box::new(action), cx));
        self.h.settle(cx);
    }

    fn agree(&self, cx: &mut TestAppContext) {
        self.click(cx, "ask-ok");
    }

    fn click(&self, cx: &mut TestAppContext, id: impl Into<gpui_kit::ElementId>) {
        let id = id.into();
        self.h.with(cx, |w, cx| w.click(id, cx));
        self.h.settle(cx);
    }

    fn tags(&self) -> String {
        git(&self.dir, &["tag"])
    }
}

fn tag(name: &str) -> Step {
    Step::Tag {
        name: name.into(),
        message: String::new(),
    }
}

#[gpui_kit::test]
fn a_flow_is_previewed_filled_in_then_runs(cx: &mut TestAppContext) {
    let bed = Bed::new(cx, vec![tag("v{version}"), tag("also-{version}")]);
    bed.click(cx, ("flow-run", 0usize));
    // The value is needed: the button runs nothing yet.
    bed.agree(cx);
    assert!(dialog_open(&bed.h, cx));
    let view = bed
        .tab
        .read_with(cx, |t, _| t.flow_preview.clone().unwrap());
    bed.h.with(cx, |w, cx| {
        view.update(cx, |v, cx| v.type_in(0, "1.0", w, cx))
    });
    bed.h.settle(cx);
    view.read_with(cx, |v, _| {
        assert_eq!(v.lines(), ["git tag v1.0", "git tag also-1.0"]);
    });
    assert_eq!(bed.tags(), "", "nothing runs before it is confirmed");
    bed.agree(cx);
    assert_eq!(bed.tags(), "also-1.0\nv1.0\n");
    bed.tab.read_with(cx, |t, _| {
        assert_eq!(t.op_notice, Some(s::flow_finished("Release", 2)));
        assert_eq!(t.op_error, None);
    });
    assert!(!dialog_open(&bed.h, cx));
}

#[gpui_kit::test]
fn a_repository_that_changed_is_shown_again_and_a_failure_lists_the_steps(cx: &mut TestAppContext) {
    let push = Step::Push;
    let bed = Bed::new(cx, vec![tag("one"), push, tag("two")]);
    git(&bed.dir, &["remote", "add", "origin", "../nowhere"]);
    bed.click(cx, ("flow-run", 0usize));
    git(&bed.dir, &["switch", "-q", "-c", "other"]);
    bed.agree(cx);
    assert_eq!(bed.tags(), "", "another branch is checked out now");
    assert!(dialog_open(&bed.h, cx), "looked at again");
    bed.agree(cx);
    assert_eq!(bed.tags(), "one\n");
    bed.tab.read_with(cx, |t, _| {
        let (done, why) = t.flow_stopped.clone().unwrap();
        assert_eq!(done, 1);
        assert!(why.is_some_and(|w| !w.is_empty()));
    });
    assert!(dialog_open(&bed.h, cx), "every step and how it ended");
}

#[gpui_kit::test]
fn a_repositorys_flow_file_with_a_command_is_refused(cx: &mut TestAppContext) {
    let bed = Bed::new(cx, vec![]);
    let path = bed.dir.join(REPO_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = "version = 1\n[[flow]]\nname = \"X\"\n[[flow.step]]\ndo = \"fetch\"\n\
                [[flow.step]]\ndo = \"command\"\nrun = [\"calc\"]\n";
    std::fs::write(&path, text).unwrap();
    bed.h.with(cx, |w, cx| w.close_all_dialogs(cx));
    bed.press(cx, crate::ui::keymap::OpenFlows);
    bed.h.with(cx, |w, _| {
        assert!(
            w.try_find(("flow-run", 1000usize)).is_none(),
            "nothing of it can be run"
        );
    });
}

#[gpui_kit::test]
fn a_new_flow_is_written_and_shared_without_its_program(cx: &mut TestAppContext) {
    let bed = Bed::new(cx, vec![]);
    bed.click(cx, "flow-new");
    bed.agree(cx);
    assert!(dialog_open(&bed.h, cx), "it needs a name");
    let editor = bed.tab.read_with(cx, |t, _| t.flow_editor.clone().unwrap());
    let write = |cx: &mut TestAppContext, step: Step| {
        bed.h.with(cx, |w, cx| {
            editor.update(cx, |e, cx| e.write("Mine", step, w, cx));
        });
        bed.h.settle(cx);
    };
    let command = |words: &[&str]| Step::Command {
        run: words.iter().map(|w| w.to_string()).collect(),
    };
    write(cx, command(&["npm", "test", "a b"]));
    bed.agree(cx);
    let mine = bed.own();
    assert_eq!(mine[0].name, "Mine");
    assert_eq!(
        mine[0].steps.last(),
        Some(&command(&["npm", "test", "a b"]))
    );

    let flow = mine[0].clone();
    bed.h.with(cx, |w, cx| {
        w.close_all_dialogs(cx);
        bed.tab.update(cx, |t, cx| t.share_flow(&flow, w, cx));
    });
    bed.h.settle(cx);
    assert!(
        !bed.dir.join(REPO_FILE).exists(),
        "said before it is written"
    );
    bed.agree(cx);
    let shared = file::load_repo(&bed.dir).unwrap().flows;
    assert_eq!(shared[0].steps, mine[0].steps[..4]);
}
