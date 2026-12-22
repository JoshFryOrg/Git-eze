use super::release::Asset;
use super::*;
use crate::forge::github::fake::FakeGh;
use crate::git::Wait as _;

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn rel(tag: &str, names: &[&str]) -> Release {
    Release {
        tag_name: tag.into(),
        assets: names
            .iter()
            .map(|n| Asset {
                name: n.to_string(),
                digest: None,
            })
            .collect(),
    }
}

#[test]
fn download_passes_with_the_published_checksum() {
    let f = FakeGh::new();
    let log = CommandLog::default();
    let gh = gh_runner(&f.program, f.dir.path(), &log);
    let body = b"the josh program";
    f.asset("j.zip", body);
    f.asset("j.zip.sha256", format!("{}  j.zip\n", hex(body)).as_bytes());
    let r = rel("r1", &["j.zip", "j.zip.sha256"]);
    let pick = Pick {
        asset: "j.zip".into(),
        packing: Packing::Archive,
        sha_asset: Some("j.zip.sha256".into()),
        digest: None,
    };
    let out = tempfile::tempdir().unwrap();
    let file = download_verified(
        &direct::Source::Gh(gh.clone()),
        "o/r",
        &r,
        &pick,
        out.path(),
    )
    .wait()
    .unwrap();
    assert_eq!(std::fs::read(file).unwrap(), body);
    let calls = f.calls();
    assert!(calls[0].starts_with("release download r1 -R o/r --pattern j.zip.sha256 --dir"));
    assert!(calls[1].starts_with("release download r1 -R o/r --pattern j.zip --dir"));
    assert_eq!(log.len(), 2);
    assert!(log.snapshot().iter().all(|e| !e.background));
}

#[test]
fn download_fails_and_is_deleted_on_a_wrong_checksum() {
    let f = FakeGh::new();
    let log = CommandLog::default();
    let gh = gh_runner(&f.program, f.dir.path(), &log);
    f.asset("j.zip", b"tampered");
    f.asset("j.zip.sha256", hex(b"original").as_bytes());
    let r = rel("r1", &["j.zip", "j.zip.sha256"]);
    let pick = release::pick_named_for_test(&r, "j.zip");
    let out = tempfile::tempdir().unwrap();
    assert_eq!(
        download_verified(
            &direct::Source::Gh(gh.clone()),
            "o/r",
            &r,
            &pick,
            out.path()
        )
        .wait(),
        Err(UpdateError::ChecksumMismatch {
            asset: "j.zip".into()
        })
    );
    assert!(!out.path().join("j.zip").exists());
    // GitHub's digest is used when there is no .sha256 file; neither means refuse.
    let mut no_sum = pick.clone();
    no_sum.sha_asset = None;
    assert_eq!(
        download_verified(
            &direct::Source::Gh(gh.clone()),
            "o/r",
            &r,
            &no_sum,
            out.path()
        )
        .wait(),
        Err(UpdateError::NoChecksum("j.zip".into()))
    );
    no_sum.digest = Some(format!("sha256:{}", hex(b"tampered")));
    assert!(
        download_verified(
            &direct::Source::Gh(gh.clone()),
            "o/r",
            &r,
            &no_sum,
            out.path()
        )
        .wait()
        .is_ok()
    );
}

#[test]
fn app_release_reads_the_one_repository() {
    let f = FakeGh::new();
    let log = CommandLog::default();
    let gh = gh_runner(&f.program, f.dir.path(), &log);
    f.fail(
        "release-view",
        "GraphQL: Could not resolve to a Repository with the name 'Rix-Group/Git-eze'.",
    );
    assert_eq!(latest_app_release(&gh).wait(), Ok(None));
    let calls = f.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].contains(release::APP_REPO), "{calls:?}");
    // Signed out is an answer, not a reason to try the old name.
    f.fail(
        "release-view",
        "To get started with GitHub CLI, please run:  gh auth login",
    );
    assert_eq!(
        latest_app_release(&gh).wait(),
        Err(UpdateError::GhSignedOut)
    );
    std::fs::remove_file(f.dir.path().join("release-view.err")).unwrap();
    f.answer("release-view", include_str!("fixtures/gh_release.json"));
    let (repo, r) = latest_app_release(&gh).wait().unwrap().unwrap();
    assert_eq!((repo, r.version().as_str()), (release::APP_REPO, "2.107.0"));
}

#[test]
fn no_release_missing_and_signed_out_gh() {
    let f = FakeGh::new();
    let log = CommandLog::default();
    let gh = gh_runner(&f.program, f.dir.path(), &log);
    f.fail("release-view", "release not found");
    assert_eq!(latest_release(&gh, release::APP_REPO).wait(), Ok(None));
    f.fail(
        "release-view",
        "To get started with GitHub CLI, please run:  gh auth login",
    );
    assert_eq!(
        latest_release(&gh, release::APP_REPO).wait(),
        Err(UpdateError::GhSignedOut)
    );
    std::fs::remove_file(f.dir.path().join("release-view.err")).unwrap();
    f.answer("release-view", include_str!("fixtures/gh_release.json"));
    assert_eq!(
        latest_release(&gh, release::GH_REPO)
            .wait()
            .unwrap()
            .unwrap()
            .version(),
        "2.107.0"
    );
    let missing = gh_runner(&f.dir.path().join("nope"), f.dir.path(), &log);
    assert_eq!(
        latest_release(&missing, release::GH_REPO).wait(),
        Err(UpdateError::GhMissing)
    );
    assert_eq!(
        gh_state(&f.dir.path().join("nope"), &log).wait(),
        GhState::Missing
    );
    f.answer(
        "auth-status",
        include_str!("../forge/github/fixtures/auth_none.json"),
    );
    assert_eq!(gh_state(&f.program, &log).wait(), GhState::SignedOut);
    f.answer(
        "auth-status",
        include_str!("../forge/github/fixtures/auth_ok.json"),
    );
    assert_eq!(gh_state(&f.program, &log).wait(), GhState::Ready);
    // Signed in on the user's own gh: updates read through it, not an app account.
    let data = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(data.path().join("gh-accounts/1")).unwrap();
    assert_eq!(
        account_dir(&f.program, &log, Some(data.path())).wait(),
        None
    );
    // Signed out everywhere: no folder is picked.
    f.answer(
        "auth-status",
        include_str!("../forge/github/fixtures/auth_none.json"),
    );
    assert_eq!(
        account_dir(&f.program, &log, Some(data.path())).wait(),
        None
    );
}

/// Makes an archive holding `dir/name` with the system tar, as a release would publish it.
fn make_archive(tar: &Path, src: &Path, archive: &Path) {
    let mut args: Vec<std::ffi::OsString> = vec![];
    if cfg!(windows) {
        args.push("-a".into());
        args.push("-cf".into());
    } else {
        args.push("-czf".into());
    }
    args.push(archive.as_os_str().into());
    args.push("-C".into());
    args.push(src.as_os_str().into());
    args.push(".".into());
    Runner::new(tar, src, CommandLog::default())
        .run(args, Mode::User)
        .unwrap();
}

#[test]
fn installs_josh_into_the_tools_folder() {
    let tar = tar_program();
    if Runner::new(&tar, ".", CommandLog::default())
        .run(["--version"], Mode::Background)
        .is_err()
    {
        println!("SKIPPED: no system tar at {}", tar.display());
        return;
    }
    let p = Platform::current();
    let f = FakeGh::new();
    let log = CommandLog::default();
    let gh = gh_runner(&f.program, f.dir.path(), &log);
    let src = tempfile::tempdir().unwrap();
    std::fs::create_dir(src.path().join("bin")).unwrap();
    std::fs::write(src.path().join("bin").join(p.exe("josh")), b"josh binary").unwrap();
    let ext = if p.os == Os::Windows { "zip" } else { "tar.gz" };
    let name = format!("josh-1.0-{}.{ext}", p.target());
    let arch_dir = tempfile::tempdir().unwrap();
    let archive = arch_dir.path().join(&name);
    make_archive(&tar, src.path(), &archive);
    let bytes = std::fs::read(&archive).unwrap();
    f.asset(&name, &bytes);
    f.asset(&format!("{name}.sha256"), hex(&bytes).as_bytes());
    let r = rel("r1.0", &[&name, &format!("{name}.sha256")]);
    let tools = tempfile::tempdir().unwrap();
    let dest = install_josh(&gh, &r, p, tools.path(), &tar).wait().unwrap();
    assert_eq!(dest, tools.path().join(p.exe("josh")));
    assert_eq!(std::fs::read(&dest).unwrap(), b"josh binary");
    assert!(!tools.path().join(".download").exists(), "cleaned up");
    // A platform the release has no asset for: said so, nothing written. (Not "x86_64 Linux":
    // on a Linux host the release above holds exactly that asset.)
    let other = Platform {
        os: Os::Linux,
        arch: "riscv64",
    };
    assert!(matches!(
        install_josh(&gh, &r, other, tools.path(), &tar).wait(),
        Err(UpdateError::NoAsset(_))
    ));
}

#[test]
fn swaps_a_copy_of_the_binary_and_cleans_up() {
    let d = tempfile::tempdir().unwrap();
    let current = d.path().join("git-eze.exe");
    let new = d.path().join("new.exe");
    std::fs::write(&current, b"old version").unwrap();
    std::fs::write(&new, b"new version").unwrap();
    let old = swap_binary(&current, &new).unwrap();
    assert_eq!(old, d.path().join("git-eze.exe.old"));
    assert_eq!(std::fs::read(&current).unwrap(), b"new version");
    assert_eq!(std::fs::read(&old).unwrap(), b"old version");
    let lib = d.path().join(Platform::current().pdfium_library());
    let old_lib = old_binary(&lib);
    std::fs::write(&old_lib, b"old library").unwrap();
    clean_old_binary(&current);
    assert!(!old.exists());
    assert!(!old_lib.exists(), "the library left aside goes too");
    // A missing replacement leaves the running program where it was.
    assert!(swap_binary(&current, &d.path().join("absent")).is_err());
    assert_eq!(std::fs::read(&current).unwrap(), b"new version");
}

#[test]
fn update_commands_per_platform() {
    let w = update_command(Tool::Gh, Os::Windows).unwrap();
    assert_eq!(
        w.display(),
        "winget upgrade --id GitHub.cli -e --accept-source-agreements --accept-package-agreements"
    );
    assert_eq!(
        update_command(Tool::Git, Os::Windows).unwrap().display(),
        "git update-git-for-windows -y"
    );
    assert_eq!(
        update_command(Tool::Git, Os::Mac).unwrap().display(),
        "brew upgrade git"
    );
    let l = update_command(Tool::Gh, Os::Linux).unwrap();
    assert!(!l.runnable);
    assert_eq!(
        run_update_command(&l, Path::new("git"), &CommandLog::default()).wait(),
        Err(UpdateError::Failed(l.display()))
    );
    assert_eq!(update_command(Tool::Josh, Os::Windows), None);
    assert_eq!(update_command(Tool::App, Os::Mac), None);
}

#[test]
fn install_commands_per_platform() {
    assert_eq!(
        install_command(Tool::Git, Os::Windows).unwrap().display(),
        "winget install --id Git.Git -e --source winget --accept-source-agreements --accept-package-agreements"
    );
    assert_eq!(
        install_command(Tool::Gh, Os::Mac).unwrap().display(),
        "brew install gh"
    );
    assert!(!install_command(Tool::Gh, Os::Linux).unwrap().runnable);
    assert_eq!(install_command(Tool::Josh, Os::Linux), None);
}

#[test]
fn checks_at_most_daily() {
    assert!(check_due(None, 100));
    assert!(!check_due(Some(100), 100 + DAY_SECS - 1));
    assert!(check_due(Some(100), 100 + DAY_SECS));
    assert!(!check_due(Some(500), 100), "a clock set back waits");
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("sub").join("update-check.txt");
    assert_eq!(read_stamp(&f), None);
    write_stamp(&f, 1234);
    assert_eq!(read_stamp(&f), Some(1234));
}

#[test]
fn waiting_updates() {
    let st = |installed: Option<&str>, tag: Option<&str>| ToolStatus {
        tool: Tool::Gh,
        installed: installed.map(str::to_string),
        latest: tag.map(|t| rel(t, &[])),
        latest_note: None,
    };
    assert!(st(Some("2.103.3"), Some("v2.107.0")).update_waiting());
    assert!(!st(Some("2.107.0"), Some("v2.107.0")).update_waiting());
    assert!(!st(None, Some("v2.107.0")).update_waiting());
    assert!(!st(Some("2.1"), None).update_waiting());
    let r = Report {
        gh: GhState::Ready,
        tools: vec![st(Some("1"), Some("v1")), st(Some("1"), Some("v2"))],
    };
    assert!(r.any_waiting());
    assert_eq!(
        source_repo(
            Tool::Git,
            Platform {
                os: Os::Linux,
                arch: "x86_64"
            }
        ),
        None
    );
    assert_eq!(
        source_repo(
            Tool::Git,
            Platform {
                os: Os::Windows,
                arch: "x86_64"
            }
        ),
        Some(release::GIT_FOR_WINDOWS_REPO)
    );
}

#[test]
fn windows_self_update_leaves_a_checked_installer() {
    let f = FakeGh::new();
    let name = "git-eze-0.2.0-x86_64-pc-windows-msvc.msi";
    let body = b"msi bytes";
    f.asset(name, body);
    f.asset(&format!("{name}.sha256"), hex(body).as_bytes());
    let r = rel("v0.2.0", &[name, &format!("{name}.sha256")]);
    let work = tempfile::tempdir().unwrap();
    let work = work.path().join("update-download");
    let gh = gh_runner(&f.program, &std::env::temp_dir(), &CommandLog::default());
    let win = Platform {
        os: Os::Windows,
        arch: "x86_64",
    };
    let current = work.with_file_name("git-eze.exe");
    let got = self_update(
        &direct::Source::Gh(gh),
        release::APP_REPO,
        &r,
        win,
        &current,
        &work,
        Path::new("tar"),
    )
    .wait()
    .unwrap();
    assert_eq!(got, SelfUpdate::Installer(work.join(name)));
    assert_eq!(std::fs::read(work.join(name)).unwrap(), body);
    assert!(!current.exists(), "nothing swapped on Windows");
}
