//! The app's binary in its sequence-editor helper mode (`rustygit --sequence-editor <prepared>
//! <todo>`), as git runs it during an interactive rebase. Being an integration test also makes
//! `cargo test` build the binary that the unit tests in `git::rebase` drive git with.

use std::process::Command;

#[test]
fn copies_the_prepared_todo_over_gits() {
    let tmp = tempfile::tempdir().unwrap();
    let prepared = tmp.path().join("prepared todo.txt");
    let target = tmp.path().join("git-rebase-todo");
    std::fs::write(&prepared, "pick abc\n").unwrap();
    std::fs::write(&target, "pick def\n").unwrap();
    let status = Command::new(env!("CARGO_BIN_EXE_rustygit"))
        .arg("--sequence-editor")
        .arg(&prepared)
        .arg(&target)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "pick abc\n");
}
