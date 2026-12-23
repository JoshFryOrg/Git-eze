use super::*;

fn facts() -> Facts {
    Facts {
        head: Some("topic".into()),
        branches: vec![
            ("topic".into(), None),
            ("main".into(), Some("origin/main".into())),
        ],
        remote_branches: vec!["origin/main".into(), "origin/develop".into()],
        remotes: vec!["mirror".into(), "origin".into()],
        tags: vec!["v1.0".into()],
        ci: Some("o/r".into()),
        ..Default::default()
    }
}

fn go(steps: Vec<Step>, values: &[(&str, &str)], f: Facts) -> Result<Vec<Planned>, String> {
    let flow = Flow {
        name: "F".into(),
        steps,
    };
    let values: Vec<_> = values
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    plan(&flow, Owner::Mine, &values, f).map_err(|e| e.to_string())
}

fn switch(b: &str) -> Step {
    Step::Switch { branch: b.into() }
}

fn merge(b: &str) -> Step {
    Step::Merge { branch: b.into() }
}

fn tag(name: &str, message: &str) -> Step {
    Step::Tag {
        name: name.into(),
        message: message.into(),
    }
}

fn push_tag(name: &str) -> Step {
    Step::PushTag { name: name.into() }
}

#[test]
fn every_step_is_shown_filled_in_on_the_branch_it_will_act_on() {
    let steps = vec![
        Step::Fetch,
        Step::Push,
        switch("main"),
        Step::Pull,
        merge("origin/develop"),
        Step::Push,
        tag("v{version}", "Version {version}"),
        push_tag("v{version}"),
        switch("develop"),
        Step::Pull,
        Step::StartRun {
            workflow: "Deploy".into(),
            on: "v{version}".into(),
            inputs: vec![("version".into(), "{version}".into())],
        },
    ];
    let p = go(steps, &[("version", "2.0")], facts()).unwrap();
    let lines: Vec<_> = p.iter().map(|s| &*s.command).collect();
    assert_eq!(
        lines,
        [
            "git fetch --all --prune",
            "git push -u origin topic",
            "git switch main",
            "git pull --no-rebase --ff",
            "git merge origin/develop",
            "git push",
            "git tag -a v2.0 -m \"Version 2.0\"",
            "git push origin refs/tags/v2.0",
            "git switch -c develop --track origin/develop",
            "git pull --no-rebase --ff",
            "start Deploy in o/r on v2.0, version=2.0",
        ]
    );
    let on: Vec<_> = p.iter().map(|s| s.branch.as_deref().unwrap()).collect();
    assert_eq!(on[1..4], ["topic", "topic", "main"]);
    assert_eq!(on[9], "develop");
    assert_eq!(
        p[4].act,
        Act::Merge {
            branch: "origin/develop".into(),
            full: "refs/remotes/origin/develop".into()
        }
    );
    assert!(matches!(&p[5].act, Act::Push { to, first: false } if to == "origin/main"));
    assert!(!lines.iter().any(|l| l.contains("force")));
}

#[test]
fn a_step_that_can_not_work_is_said_before_anything_runs() {
    let detached = || Facts {
        head: None,
        ..facts()
    };
    let bare = || Facts {
        remotes: vec![],
        ci: None,
        ..facts()
    };
    let set = |key: &str| Facts {
        push: PushConfig::parse(format!("{key}\nfork\0").as_bytes()),
        ..facts()
    };
    let run = || Step::StartRun {
        workflow: "x".into(),
        on: String::new(),
        inputs: vec![],
    };
    for (steps, f, says) in [
        (
            vec![Step::Fetch, switch("nope")],
            facts(),
            "Step 2 can't run: there is no branch called nope",
        ),
        (vec![merge("nope")], facts(), "no branch called nope"),
        (
            vec![merge("topic")],
            facts(),
            "already the checked-out branch",
        ),
        (vec![Step::Pull], facts(), "topic follows no branch"),
        (vec![Step::Pull], detached(), "no branch is checked out"),
        (vec![Step::Push], detached(), "no branch is checked out"),
        (vec![Step::Push], bare(), "no server to push to"),
        (vec![push_tag("v1.0")], bare(), "no server to push to"),
        (
            vec![switch("main"), Step::Push],
            set("remote.pushdefault"),
            "somewhere other than origin/main",
        ),
        (
            vec![Step::Push],
            set("remote.origin.push"),
            "somewhere other than origin/topic",
        ),
        (
            vec![push_tag("v1.0")],
            set("remote.origin.push"),
            "somewhere other than origin",
        ),
        (vec![tag("v1.0", "")], facts(), "already a tag called v1.0"),
        (vec![push_tag("v9")], facts(), "no tag called v9"),
        (vec![run()], bare(), "can't be started"),
        (
            vec![Step::Command {
                run: vec!["no-such-program-here".into()],
            }],
            facts(),
            "was not found",
        ),
    ] {
        let e = go(steps, &[], f).unwrap_err();
        assert!(e.contains(says), "{e}");
    }
}

#[test]
fn a_value_is_text_and_must_still_make_a_good_name() {
    let steps = || vec![tag("{v}", "{v}")];
    for bad in ["-d", "--delete", "a b", "x..y", "a:b", "v1.0 --force"] {
        let e = go(steps(), &[("v", bad)], facts()).unwrap_err();
        assert!(e.contains("not a name git accepts"), "{bad}: {e}");
    }
    assert!(
        go(steps(), &[], facts())
            .unwrap_err()
            .contains("a value for v is needed")
    );
    assert!(go(steps(), &[("v", "1"), ("w", "1")], facts()).is_err());
}

#[test]
fn a_program_is_found_once_and_shown_in_full() {
    let (dir, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let file = if cfg!(windows) { "tool.cmd" } else { "tool" };
    for d in [&dir, &other] {
        let p = d.path().join(file);
        std::fs::write(&p, "").unwrap();
        #[cfg(unix)]
        crate::git::repo::testutil::make_executable(&p);
    }
    let path = std::env::join_paths([Path::new("."), dir.path(), other.path()]).unwrap();
    let found = |name: &str, root: &Path| find_program(name, root, Some(&path));
    let nowhere = Path::new("nowhere");
    assert_eq!(found("tool", nowhere), Some(dir.path().join(file)));
    assert_eq!(
        found("./tool", other.path()),
        Some(other.path().join("./").join(file))
    );
    assert_eq!(found("other-tool", nowhere), None);
    assert_eq!(
        find_program("tool", dir.path(), None),
        None,
        "never the current folder"
    );

    let f = Facts {
        path: Some(path.clone()),
        ..facts()
    };
    let run = ["tool", "a b", "&&", "{x}", ""].map(String::from).to_vec();
    let p = go(vec![Step::Command { run }], &[("x", "$(id) | \"y\"")], f).unwrap();
    // The folder can hold something that needs quotes: Windows' short names have a `~`.
    let program = shown(&dir.path().join(file).to_string_lossy(), &[]);
    assert_eq!(
        p[0].command,
        format!("{program} \"a b\" \"&&\" \"$(id) | \\\"y\\\"\" \"\""),
        "{}",
        p[0].command
    );
}

#[test]
fn any_difference_gives_another_plan_id() {
    let plan = Plan {
        flow: "F".into(),
        owner: Owner::Repository,
        values: vec![],
        steps: go(vec![Step::Fetch, Step::Push], &[], facts()).unwrap(),
        file: "ab".into(),
    };
    let mut other = plan.clone();
    assert_eq!(plan.id(), other.id());
    other.file = "ac".into();
    assert_ne!(plan.id(), other.id());
    let mut other = plan.clone();
    other.steps[1].act = Act::Push {
        to: "origin/main".into(),
        first: false,
    };
    assert_ne!(plan.id(), other.id());
}
