//! Finishing a Windows update (maintainer, 2026-12-18: "after an update, start the latest
//! Git-eze"). The installer cannot replace a running program, so the app copies itself next to the
//! checked `.msi`, starts the copy with [`FLAG`] and quits. The copy waits for the app to close,
//! runs the installer (through [`Runner`], logged like any command). The installer's finished screen
//! starts the new version, from its ticked "Launch Git-eze" box (maintainer, 2026-12-21,
//! decisions/git-eze.md D17), so the helper starts nothing after it. Starting the copy is the one
//! spawn outside `Runner`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::git::{CommandLog, Mode, Runner};

use super::UpdateError;

/// The helper mode of the app's binary: `git-eze --finish-update <installer> <pid to wait for>`.
pub const FLAG: &str = "--finish-update";

/// The helper's arguments (after the program).
pub fn helper_args(msi: &Path, pid: u32) -> Vec<OsString> {
    vec![
        FLAG.into(),
        msi.as_os_str().to_owned(),
        pid.to_string().into(),
    ]
}

/// What a helper call asks for: the installer and the process to wait for.
pub fn parse(args: &[OsString]) -> Option<Result<(PathBuf, u32), String>> {
    if args.get(1).and_then(|a| a.to_str()) != Some(FLAG) {
        return None;
    }
    Some(match (args.get(2), args.get(3).and_then(|p| p.to_str())) {
        (Some(msi), Some(pid)) => pid
            .parse()
            .map(|pid| (PathBuf::from(msi), pid))
            .map_err(|_| format!("not a process id: {pid}")),
        _ => Err(format!("usage: git-eze {FLAG} <installer> <pid>")),
    })
}

/// Starts the helper: a copy of `exe` beside the installer, so the installer can replace `exe`.
/// The copy runs on after the app quits; it is the app's own binary, not a command.
pub fn start(exe: &Path, msi: &Path) -> Result<(), UpdateError> {
    let dir = msi.parent().unwrap_or(Path::new("."));
    let copy = dir.join("git-eze-finish-update.exe");
    std::fs::copy(exe, &copy).map_err(|e| UpdateError::Failed(e.to_string()))?;
    let mut cmd = std::process::Command::new(&copy);
    cmd.args(helper_args(msi, std::process::id()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // No console window, and not ended with the app.
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| UpdateError::Failed(e.to_string()))
}

/// The helper mode: `None` when `args` is not a helper call (the app starts normally).
pub fn helper_main(args: &[OsString]) -> Option<i32> {
    let (msi, pid) = match parse(args)? {
        Ok(v) => v,
        Err(e) => {
            eprintln!("git-eze: {e}");
            return Some(2);
        }
    };
    wait_for_exit(pid);
    let dir = msi
        .parent()
        .map_or_else(std::env::temp_dir, Path::to_path_buf);
    let installed = Runner::new("msiexec", dir, CommandLog::default())
        .run(super::release::msiexec_args(&msi), Mode::User);
    match installed {
        Ok(_) => Some(0),
        Err(e) => {
            eprintln!("git-eze: the installer did not finish: {e}");
            Some(1)
        }
    }
}

/// Waits (at most two minutes) for the app that started the helper to close.
#[cfg(windows)]
fn wait_for_exit(pid: u32) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: a handle from OpenProcess is waited on and closed once; a null handle (the process
    // has already gone) is skipped.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !h.is_null() {
            WaitForSingleObject(h, 120_000);
            CloseHandle(h);
        }
    }
}

#[cfg(not(windows))]
fn wait_for_exit(_pid: u32) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    #[test]
    fn helper_arguments_round_trip() {
        let a = helper_args(Path::new("C:/t/app.msi"), 42);
        let mut full = os(&["git-eze"]);
        full.extend(a);
        assert_eq!(parse(&full), Some(Ok((PathBuf::from("C:/t/app.msi"), 42))));
    }

    #[test]
    fn other_calls_are_not_the_helper() {
        assert_eq!(parse(&os(&["git-eze"])), None);
        assert_eq!(parse(&os(&["git-eze", "C:/repo"])), None);
        assert!(matches!(
            parse(&os(&["git-eze", FLAG, "a.msi"])),
            Some(Err(_))
        ));
        assert!(matches!(
            parse(&os(&["git-eze", FLAG, "a", "x"])),
            Some(Err(_))
        ));
    }
}
