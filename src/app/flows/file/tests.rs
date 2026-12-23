use super::*;

const GOOD: &str = r#"
version = 1

[[flow]]
name = "Release"

[[flow.step]]
do = "fetch"
[[flow.step]]
do = "switch"
branch = "main"
[[flow.step]]
do = "merge"
branch = "origin/develop"
[[flow.step]]
do = "tag"
name = "v{version}"
message = "Version {version}"
[[flow.step]]
do = "push-tag"
name = "v{version}"
"#;

const OWN: &str = r#"
version = 1
[[flow]]
name = "Mine"
[[flow.step]]
do = "command"
run = ["npm", "test", "--", "a b"]
[[flow.step]]
do = "start-run"
workflow = "Release"
inputs = { version = "{version}", level = "info" }
"#;

/// One flow with one step written as `step`.
fn with(step: &str) -> String {
    format!("version = 1\n[[flow]]\nname = \"F\"\n[[flow.step]]\n{step}\n")
}

fn repo(text: &str) -> Result<Vec<Flow>, FileError> {
    read(text.as_bytes(), Owner::Repository).map(|l| l.flows)
}

fn why(text: &str) -> String {
    repo(text).unwrap_err().to_string()
}

#[test]
fn a_flow_file_is_read_and_written_back_the_same() {
    let flows = repo(GOOD).unwrap();
    assert_eq!(flows[0].steps.len(), 5);
    assert_eq!(repo(&write(&flows).unwrap()).unwrap(), flows);
    let own = read(OWN.as_bytes(), Owner::Mine).unwrap().flows;
    let again = write(&own).unwrap();
    assert_eq!(read(again.as_bytes(), Owner::Mine).unwrap().flows, own);
    assert_eq!(repo("version = 1\n").unwrap(), []);
    // A byte order mark and Windows line ends are how some editors save.
    let windows = format!("\u{feff}{}", GOOD.replace('\n', "\r\n"));
    assert_eq!(repo(&windows).unwrap(), flows);
}

#[test]
fn a_repositorys_file_with_a_command_or_a_ci_run_is_refused_whole() {
    let e = why(&format!(
        "{GOOD}\n[[flow.step]]\ndo = \"command\"\nrun = [\"calc\"]\n"
    ));
    assert!(
        e.contains("Release: step 6") && e.contains("can't run a program"),
        "{e}"
    );
    // Said for what it is, whatever else is wrong with the step.
    assert!(why(&with("do = \"command\"\nx = 1")).contains("can't run a program"));
    let e = why(&with("do = \"start-run\"\nworkflow = \"x\""));
    assert!(e.contains("can't start a CI run"), "{e}");
    assert!(matches!(
        check_flow(
            &read(OWN.as_bytes(), Owner::Mine).unwrap().flows[0],
            Owner::Repository
        ),
        Err(Problem::Step {
            step: 1,
            what: StepProblem::CommandHere
        })
    ));
}

#[test]
fn anything_not_known_refuses_the_whole_file() {
    for (text, says) in [
        (with("do = \"run\""), "no step called run"),
        (with("do = \"Fetch\""), "no step called Fetch"),
        (
            with("do = \"fetch\"\nforce = true"),
            "force is not something",
        ),
        (
            with("do = \"push\"\ncommand = \"x\""),
            "command is not something",
        ),
        (with("branch = \"main\""), "do is missing"),
        (with("do = \"switch\""), "branch is missing"),
        (
            with("do = \"switch\"\nbranch = 1"),
            "branch is not the right kind",
        ),
        (with("do = [\"fetch\"]"), "do is not the right kind"),
        (
            format!("run = \"x\"\n{GOOD}"),
            "run is not something a flow file has",
        ),
        (
            GOOD.replace("name = \"Release\"", "name = \"R\"\nshell = \"x\""),
            "shell is not",
        ),
        (GOOD.replace("version = 1", "version = 2"), "newer version"),
        (GOOD.replace("version = 1", ""), "version = 1"),
        ("version = 1\n[[flow]]\nname = \"A\"\n".into(), "no steps"),
        ("version = 1\n[[flow]]\nstep = []\n".into(), "needs a name"),
        ("version = 1\nflow = 3\n".into(), "[[flow]]"),
        ("version = 1\nflow = [1]\n".into(), "[[flow]]"),
        ("version = 1\nx = \n".into(), "line 2"),
        (
            format!(
                "{GOOD}{}",
                GOOD.replace("version = 1", "")
                    .replace("Release", "RELEASE")
            ),
            "two flows",
        ),
    ] {
        assert!(why(&text).contains(says), "{text}\n{}", why(&text));
    }
}

#[test]
fn names_that_could_mislead_git_or_a_reader_are_refused() {
    for bad in [
        "-f",
        "--force",
        "a b",
        "a..b",
        "refs/x.lock",
        "HEAD",
        "@{-1}",
        "main~1",
        "+x:y",
        "",
        "v{Version}",
        "a{",
    ] {
        let text = with(&format!("do = \"switch\"\nbranch = {bad:?}"));
        assert!(repo(&text).is_err(), "{bad}");
        let text = with(&format!("do = \"tag\"\nname = {bad:?}"));
        assert!(repo(&text).is_err(), "{bad}");
    }
    for hidden in ["\\u001b[2J", "a\\u202Eb", "a\\u200Bb", "a\\nb"] {
        for text in [
            GOOD.replace("Release", hidden),
            GOOD.replace("Version {version}", hidden),
            with(&format!("do = \"merge\"\nbranch = \"{hidden}\"")),
            with(&format!("do = \"{hidden}\"")),
            with(&format!("do = \"fetch\"\n\"{hidden}\" = 1")),
        ] {
            let said = why(&text);
            assert!(!super::hidden(&said), "shown raw: {said:?}");
        }
    }
}

#[test]
fn size_limits_hold() {
    let big = format!("version = 1\n#{}", "x".repeat(MAX_BYTES as usize));
    assert_eq!(repo(&big), Err(FileError::TooBig));
    let steps = "[[flow.step]]\ndo = \"fetch\"\n".repeat(MAX_STEPS + 1);
    let many = format!("version = 1\n[[flow]]\nname = \"F\"\n{steps}");
    assert!(why(&many).contains("more than 50 steps"));
    let flows: String = (0..=MAX_FLOWS)
        .map(|i| format!("[[flow]]\nname = \"F{i}\"\n[[flow.step]]\ndo = \"fetch\"\n"))
        .collect();
    assert!(why(&format!("version = 1\n{flows}")).contains("more than 50 flows"));
    assert_eq!(
        read(&[0xff, 0xfe, 0], Owner::Repository),
        Err(FileError::NotText)
    );
    let deep = format!("version = 1\nx = {}", "[".repeat(20_000));
    assert!(
        repo(&deep).is_err(),
        "deep nesting is an error, not a crash"
    );
}

#[test]
fn a_command_is_one_program_and_its_arguments() {
    let own = |step: &str| read(with(step).as_bytes(), Owner::Mine).map(|_| ());
    assert_eq!(
        own("do = \"command\"\nrun = [\"npm\", \"{version}\"]"),
        Ok(())
    );
    for bad in [
        "run = \"npm test\"",
        "run = []",
        "run = [\"\"]",
        "run = [1]",
        "",
        "run = [\"{prog}\"]",
    ] {
        assert!(own(&format!("do = \"command\"\n{bad}")).is_err(), "{bad}");
    }
}

#[test]
fn sharing_leaves_commands_out_and_never_writes_over_a_refused_file() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut mine = read(OWN.as_bytes(), Owner::Mine).unwrap().flows.remove(0);
    let alone = sharing(root, &mine).unwrap_err();
    assert!(
        alone.to_string().contains("no steps"),
        "nothing is left to share"
    );
    mine.steps.insert(0, Step::Fetch);

    let s = sharing(root, &mine).unwrap();
    assert_eq!((s.left_out, s.replaces), (2, false));
    assert!(!root.join(".git-eze").exists(), "worked out, not written");
    share(root, &s).unwrap();
    let there = load_repo(root).unwrap();
    assert_eq!(there.flows[0].steps, [Step::Fetch]);
    assert_eq!(
        share(root, &s),
        Err(FileError::Changed),
        "written since it was worked out"
    );
    assert!(sharing(root, &mine).unwrap().replaces);

    let bad = with("do = \"command\"\nrun = [\"x\"]");
    std::fs::write(root.join(REPO_FILE), &bad).unwrap();
    assert!(sharing(root, &mine).is_err());
    assert_eq!(std::fs::read_to_string(root.join(REPO_FILE)).unwrap(), bad);
}

#[cfg(unix)]
#[test]
fn a_link_out_of_the_repository_is_never_followed() {
    let (dir, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    std::fs::write(out.path().join("flows.toml"), GOOD).unwrap();
    std::os::unix::fs::symlink(out.path(), dir.path().join(".git-eze")).unwrap();
    assert_eq!(load_repo(dir.path()), Err(FileError::Outside));
    std::fs::remove_file(out.path().join("flows.toml")).unwrap();
    let flow = repo(GOOD).unwrap().remove(0);
    let s = sharing(dir.path(), &flow).unwrap();
    assert_eq!(share(dir.path(), &s), Err(FileError::Outside));
    assert!(!out.path().join("flows.toml").exists());
}

#[test]
fn own_flows_are_saved_only_over_what_was_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config/flows.toml");
    let none = load_own(&path).unwrap();
    assert_eq!(none, Loaded::default());
    let flows = read(OWN.as_bytes(), Owner::Mine).unwrap().flows;
    save_own(&path, &flows, &none).unwrap();
    assert_eq!(save_own(&path, &[], &none), Err(FileError::Changed));
    let now = load_own(&path).unwrap();
    assert_eq!(now.find("mine").unwrap(), &flows[0]);
    save_own(&path, &[], &now).unwrap();
    assert_eq!(load_own(&path).unwrap().flows, []);
    // A file that can't be read is said, never written over as if it were empty.
    std::fs::write(&path, "not toml").unwrap();
    assert!(matches!(
        load_own(&path),
        Err(FileError::Toml { line: 1, .. })
    ));
}
