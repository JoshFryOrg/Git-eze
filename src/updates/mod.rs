//! Updates (phase 13c): Git-eze itself, `git`, `gh` and `josh`. Every network call goes through
//! the user's `gh` (`gh release view/download`), every spawn through [`Runner`] (logged), and
//! nothing is installed until the user confirms in the UI (`ui::tab::updates`).
//!
//! - **Git-eze** comes from the app repository's releases ([`release::APP_REPOS`]),
//!   checked against its published SHA-256. On Windows it is the `.msi` installer, started with
//!   `msiexec /i <file> /passive` while the app quits ([`self_update`] returns
//!   [`SelfUpdate::Installer`]). On macOS and Linux it is unpacked with the system `tar` and swapped
//!   in for the running program ([`swap_binary`]: the running file is renamed aside and removed
//!   at the next start by [`clean_old_binary`]).
//! - **josh** comes from josh-project/josh's releases into `<data>/tools` ([`install_josh`]).
//! - **git and gh** update through their own channel ([`update_command`]), shown as the exact
//!   command first; on Linux only shown (it needs `sudo`).
//! - Checks run at most once a day ([`check_due`]) and never when `no_update_check` is set.

pub mod finish;
pub mod release;
pub mod version;

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::forge::github::{self, Availability};
use crate::git::{CommandLog, GitError, Mode, Runner};
use release::{Os, Packing, Pick, Platform, Release};

/// The programs the Updates page lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    App,
    Git,
    Gh,
    Josh,
    /// Claude Code, the AI program AI assistance runs (`claude update` updates it).
    Claude,
}

impl Tool {
    pub const ALL: [Tool; 5] = [Tool::App, Tool::Git, Tool::Gh, Tool::Josh, Tool::Claude];
}

/// How one program stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolStatus {
    pub tool: Tool,
    /// `None`: not installed (or its version could not be read).
    pub installed: Option<String>,
    /// The newest release, when it could be found.
    pub latest: Option<Release>,
    /// Why the latest could not be found (no releases yet, gh missing, no source here).
    pub latest_note: Option<String>,
}

impl ToolStatus {
    pub fn latest_version(&self) -> Option<String> {
        self.latest.as_ref().map(Release::version)
    }

    /// A newer release is waiting (or josh is missing and one is published).
    pub fn update_waiting(&self) -> bool {
        match (&self.installed, self.latest_version()) {
            (Some(i), Some(l)) => version::is_newer(i, &l),
            _ => false,
        }
    }
}

/// gh's state for updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GhState {
    Missing,
    SignedOut,
    Ready,
}

/// One check of every program.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub gh: GhState,
    pub tools: Vec<ToolStatus>,
}

impl Report {
    pub fn any_waiting(&self) -> bool {
        self.tools.iter().any(ToolStatus::update_waiting)
    }

    /// The new Git-eze version to offer in the window's banner: one is waiting, gh can fetch
    /// it, and it is not the version the user put off with "Later".
    pub fn app_update_to_offer(&self, later: Option<&str>) -> Option<String> {
        if self.gh != GhState::Ready {
            return None;
        }
        let app = self.tools.iter().find(|t| t.tool == Tool::App)?;
        if !app.update_waiting() {
            return None;
        }
        app.latest_version().filter(|v| Some(v.as_str()) != later)
    }
}

/// Why an install or update did not happen, in the terms the UI shows.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum UpdateError {
    #[error("gh is needed to update")]
    GhMissing,
    #[error("gh is not signed in")]
    GhSignedOut,
    #[error("no release has been published yet")]
    NoRelease,
    #[error("no download for this computer ({0})")]
    NoAsset(String),
    #[error("the release publishes no SHA-256 for {0}")]
    NoChecksum(String),
    #[error("the download of {asset} does not match its published SHA-256")]
    ChecksumMismatch { asset: String },
    #[error("{0}")]
    Failed(String),
}

impl From<GitError> for UpdateError {
    fn from(e: GitError) -> Self {
        match github::problem(&e) {
            github::Problem::Missing => UpdateError::GhMissing,
            github::Problem::SignedOut => UpdateError::GhSignedOut,
            _ => match &e {
                GitError::Failed { stderr, .. } if release::is_no_release(stderr) => {
                    UpdateError::NoRelease
                }
                _ => UpdateError::Failed(e.to_string()),
            },
        }
    }
}

fn io_err(e: std::io::Error) -> UpdateError {
    UpdateError::Failed(e.to_string())
}

/// The user's `gh` for update work: never prompts, run from `dir`.
#[cfg(test)]
pub fn gh_runner(gh: &Path, dir: &Path, log: &CommandLog) -> Runner {
    github::runner(gh, dir, log.clone())
}

/// As [`gh_runner`], reading the sign-in in `config_dir` when given (an app account, D15).
pub fn gh_runner_in(gh: &Path, dir: &Path, log: &CommandLog, config_dir: Option<&Path>) -> Runner {
    github::accounts::runner_in(gh, dir, log.clone(), config_dir)
}

/// The gh config folder updates read through: `None` (the user's own gh) while it is signed
/// in, else the first app account folder under `data_dir` that is. Updates need any signed-in
/// account, so one added in the app is enough; nothing is changed in either config.
pub async fn account_dir(gh: &Path, log: &CommandLog, data_dir: Option<&Path>) -> Option<PathBuf> {
    if gh_state_in(gh, log, None).await != GhState::SignedOut {
        return None;
    }
    for d in data_dir
        .map(github::accounts::managed_dirs)
        .unwrap_or_default()
    {
        if gh_state_in(gh, log, Some(&d)).await == GhState::Ready {
            return Some(d);
        }
    }
    None
}

/// Whether gh can fetch updates: started, and signed in to github.com (gh's
/// release commands need a sign-in).
#[cfg(test)]
pub async fn gh_state(gh: &Path, log: &CommandLog) -> GhState {
    gh_state_in(gh, log, None).await
}

/// As [`gh_state`], reading the sign-in in `config_dir` when given.
pub async fn gh_state_in(gh: &Path, log: &CommandLog, config_dir: Option<&Path>) -> GhState {
    match github::availability_in(
        gh,
        &std::env::temp_dir(),
        log.clone(),
        Some(release::APP_REPO),
        config_dir,
    )
    .await
    {
        Availability::Missing => GhState::Missing,
        Availability::Ready { .. } => GhState::Ready,
        _ => GhState::SignedOut,
    }
}

/// The app's latest release and the repository it was found in: [`release::APP_REPOS`] in order,
/// the next tried when one does not exist or has no release yet.
pub async fn latest_app_release(
    gh: &Runner,
) -> Result<Option<(&'static str, Release)>, UpdateError> {
    for repo in release::APP_REPOS {
        match gh
            .run_async(release::view_latest(repo), Mode::Background)
            .await
        {
            Ok(out) => {
                return Ok(Some((
                    repo,
                    release::parse_release(&out).map_err(UpdateError::from)?,
                )));
            }
            Err(GitError::Failed { stderr, .. })
                if release::is_no_release(&stderr) || release::is_no_repo(&stderr) => {}
            Err(e) => return Err(UpdateError::from(e)),
        }
    }
    Ok(None)
}

/// The latest published release of `repo`; `Ok(None)` when it has none yet.
pub async fn latest_release(gh: &Runner, repo: &str) -> Result<Option<Release>, UpdateError> {
    match gh
        .run_async(release::view_latest(repo), Mode::Background)
        .await
    {
        Ok(out) => Ok(Some(
            release::parse_release(&out).map_err(UpdateError::from)?,
        )),
        Err(e) => match UpdateError::from(e) {
            UpdateError::NoRelease => Ok(None),
            other => Err(other),
        },
    }
}

/// Runs `program --version` and reads it with `parse`.
pub async fn installed_version(
    program: &Path,
    log: &CommandLog,
    parse: fn(&str) -> Option<String>,
) -> Option<String> {
    let r = Runner::new(program, std::env::temp_dir(), log.clone());
    let out = r.run_async(["--version"], Mode::Background).await.ok()?;
    parse(&String::from_utf8_lossy(&out))
}

/// Where each tool's latest release is read from on `p` (git has releases only on Windows).
pub fn source_repo(tool: Tool, p: Platform) -> Option<&'static str> {
    match tool {
        Tool::App => Some(release::APP_REPO),
        Tool::Gh => Some(release::GH_REPO),
        Tool::Josh => Some(release::JOSH_REPO),
        Tool::Git => (p.os == Os::Windows).then_some(release::GIT_FOR_WINDOWS_REPO),
        // Read through gh; `claude update` still does the update itself.
        Tool::Claude => Some(release::CLAUDE_REPO),
    }
}

/// Checks every program: versions with `--version`, latest releases through gh.
pub async fn check(
    git: &Path,
    gh: &Path,
    josh: Option<&Path>,
    claude: Option<&Path>,
    log: &CommandLog,
    config_dir: Option<&Path>,
) -> Report {
    let p = Platform::current();
    let gh_st = gh_state_in(gh, log, config_dir).await;
    let runner = gh_runner_in(gh, &std::env::temp_dir(), log, config_dir);
    // Every tool is asked at once: a slow program or release read holds up no other.
    let runner = &runner;
    let gh_ref = &gh_st;
    let tools = crate::offload::join_all(Tool::ALL.iter().map(|&tool| async move {
        let installed = match tool {
            Tool::App => Some(env!("CARGO_PKG_VERSION").to_string()),
            Tool::Git => installed_version(git, log, version::parse_git).await,
            Tool::Gh => installed_version(gh, log, version::parse_gh).await,
            Tool::Josh => match josh {
                Some(j) => installed_version(j, log, version::parse_josh).await,
                None => None,
            },
            Tool::Claude => match claude {
                Some(c) => installed_version(c, log, version::parse_claude).await,
                None => None,
            },
        };
        let (latest, latest_note) = match (source_repo(tool, p), gh_ref) {
            (None, _) => (None, None),
            (Some(_), GhState::Missing) => (None, Some(UpdateError::GhMissing.to_string())),
            (Some(_), GhState::SignedOut) => (None, Some(UpdateError::GhSignedOut.to_string())),
            (Some(_), GhState::Ready) if tool == Tool::App => {
                match latest_app_release(runner).await {
                    Ok(Some((_, r))) => (Some(r), None),
                    Ok(None) => (None, Some(UpdateError::NoRelease.to_string())),
                    Err(e) => (None, Some(e.to_string())),
                }
            }
            (Some(repo), GhState::Ready) => match latest_release(runner, repo).await {
                Ok(Some(r)) => (Some(r), None),
                Ok(None) => (None, Some(UpdateError::NoRelease.to_string())),
                Err(e) => (None, Some(e.to_string())),
            },
        };
        ToolStatus {
            tool,
            installed,
            latest,
            latest_note,
        }
    }))
    .await;
    Report { gh: gh_st, tools }
}

// Download and verify

/// The SHA-256 of a file, in lower-case hex.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    // sha2 0.11 no longer implements io::Write: feed it in chunks.
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = std::io::Read::read(&mut f, &mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Downloads `pick` of `release` into `dir` through gh and checks it against its published
/// SHA-256 (the `.sha256` asset, else GitHub's digest). A mismatched file is deleted.
pub async fn download_verified(
    gh: &Runner,
    repo: &str,
    release: &Release,
    pick: &Pick,
    dir: &Path,
) -> Result<PathBuf, UpdateError> {
    std::fs::create_dir_all(dir).map_err(io_err)?;
    let tag = &release.tag_name;
    let expected = if let Some(sha) = &pick.sha_asset {
        gh.run_async(release::download(repo, tag, sha, dir), Mode::User)
            .await?;
        let text = std::fs::read_to_string(dir.join(sha)).map_err(io_err)?;
        release::parse_sha256_file(&text)
    } else {
        pick.digest.as_deref().and_then(release::parse_digest)
    }
    .ok_or_else(|| UpdateError::NoChecksum(pick.asset.clone()))?;
    gh.run_async(release::download(repo, tag, &pick.asset, dir), Mode::User)
        .await?;
    let file = dir.join(&pick.asset);
    // Hashing a large download is file and CPU work: the blocking pool, never the caller.
    let hashed = file.clone();
    let actual = crate::offload::unblock(move || sha256_file(&hashed))
        .await
        .map_err(io_err)?;
    if actual != expected {
        let _ = std::fs::remove_file(&file);
        return Err(UpdateError::ChecksumMismatch {
            asset: pick.asset.clone(),
        });
    }
    Ok(file)
}

/// The system `tar` (Windows' own in System32, so a Git Bash GNU tar that can't read zip is
/// never picked up).
pub fn tar_program() -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        PathBuf::from(root).join("System32").join("tar.exe")
    } else {
        PathBuf::from("tar")
    }
}

/// Unpacks `archive` into the empty folder `into` and finds the program `exe` inside.
pub async fn unpack_program(
    tar: &Path,
    archive: &Path,
    into: &Path,
    exe: &str,
    log: &CommandLog,
) -> Result<PathBuf, UpdateError> {
    let _ = std::fs::remove_dir_all(into);
    std::fs::create_dir_all(into).map_err(io_err)?;
    Runner::new(tar, into, log.clone())
        .run_async(release::extract(archive, into), Mode::User)
        .await
        .map_err(|e| UpdateError::Failed(e.to_string()))?;
    find_file(into, exe).ok_or_else(|| UpdateError::Failed(format!("{exe} is not in the download")))
}

fn find_file(dir: &Path, name: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        if p.is_dir() {
            if let Some(f) = find_file(&p, name) {
                return Some(f);
            }
        } else if p.file_name().is_some_and(|n| n == name) {
            return Some(p);
        }
    }
    None
}

#[cfg(unix)]
fn make_executable(p: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755))
}
#[cfg(not(unix))]
fn make_executable(_: &Path) -> std::io::Result<()> {
    Ok(())
}

// josh

/// Installs (or updates) josh from `release` into `tools` (`<tools>/josh[.exe]`). The download
/// and unpacking happen in `<tools>/.download`, removed afterwards.
pub async fn install_josh(
    gh: &Runner,
    release: &Release,
    p: Platform,
    tools: &Path,
    tar: &Path,
) -> Result<PathBuf, UpdateError> {
    let pick = release::pick_josh(release, p).ok_or_else(|| UpdateError::NoAsset(p.target()))?;
    let work = tools.join(".download");
    let result = async {
        let file = download_verified(gh, release::JOSH_REPO, release, &pick, &work).await?;
        let exe = p.exe("josh");
        let program = match pick.packing {
            Packing::Archive => {
                unpack_program(tar, &file, &work.join("out"), &exe, &gh.log).await?
            }
            Packing::Bare | Packing::Installer => file,
        };
        let dest = tools.join(&exe);
        std::fs::copy(&program, &dest).map_err(io_err)?;
        make_executable(&dest).map_err(io_err)?;
        Ok(dest)
    }
    .await;
    let _ = std::fs::remove_dir_all(&work);
    result
}

// Git-eze itself

/// Where the running program is moved aside to while its replacement takes its place.
pub fn old_binary(current: &Path) -> PathBuf {
    let mut name = current.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    current.with_file_name(name)
}

/// Puts `new` in place of `current`: `current` is renamed to [`old_binary`] (Windows lets a
/// running program be renamed, not overwritten), then `new` is copied in. If the copy fails the
/// old program is put back.
pub fn swap_binary(current: &Path, new: &Path) -> Result<PathBuf, UpdateError> {
    let old = old_binary(current);
    let _ = std::fs::remove_file(&old);
    std::fs::rename(current, &old).map_err(io_err)?;
    if let Err(e) = std::fs::copy(new, current).and_then(|_| make_executable(current)) {
        let _ = std::fs::remove_file(current);
        let _ = std::fs::rename(&old, current);
        return Err(io_err(e));
    }
    Ok(old)
}

/// Removes the program (and the PDFium library) left aside by the last update (called at start).
pub fn clean_old_binary(current: &Path) {
    let lib = current.with_file_name(Platform::current().pdfium_library());
    for old in [old_binary(current), old_binary(&lib)] {
        if old.is_file() {
            let _ = std::fs::remove_file(old);
        }
    }
}

/// What [`self_update`] left for the caller to finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SelfUpdate {
    /// The program was swapped in place: start it again and quit.
    Swapped,
    /// A checked installer is waiting at this path (Windows): start it with
    /// [`finish::start`] (the app) or [`start_installer`] (the command line), so it can replace
    /// the program.
    Installer(PathBuf),
}

/// Downloads the app's `release` (found in `repo`, one of [`release::APP_REPOS`]) for `p` into
/// `work` and checks its SHA-256. An installer is left there for the caller; an archive is
/// unpacked and swapped in for `current`.
pub async fn self_update(
    gh: &Runner,
    repo: &str,
    release: &Release,
    p: Platform,
    current: &Path,
    work: &Path,
    tar: &Path,
) -> Result<SelfUpdate, UpdateError> {
    let pick = release::pick_app(release, p).ok_or_else(|| UpdateError::NoAsset(p.target()))?;
    let _ = std::fs::remove_dir_all(work);
    let file = download_verified(gh, repo, release, &pick, work).await;
    if pick.packing == Packing::Installer {
        // Kept: msiexec reads it after this app has quit.
        return file.map(SelfUpdate::Installer);
    }
    let result = async {
        let file = file?;
        let out = work.join("out");
        let new_name = p.exe(release::APP_PROGRAM);
        let program = unpack_program(tar, &file, &out, &new_name, &gh.log).await?;
        swap_binary(current, &program)?;
        // The command line beside the app is replaced too, when the archive has it.
        let cli = current.with_file_name(p.exe(crate::cli::BIN));
        if let Some(new_cli) = find_file(&out, &p.exe(crate::cli::BIN)) {
            if cli.is_file() {
                swap_binary(&cli, &new_cli)?;
            } else {
                std::fs::copy(&new_cli, &cli).map_err(io_err)?;
                make_executable(&cli).map_err(io_err)?;
            }
        }
        // So is the PDFium library (PDF pages in file previews), when the archive has it. A
        // loaded library can be renamed but not overwritten, as the program.
        let lib_name = p.pdfium_library();
        if let Some(new_lib) = find_file(&out, lib_name) {
            let lib = current.with_file_name(lib_name);
            if lib.is_file() {
                swap_binary(&lib, &new_lib)?;
            } else {
                std::fs::copy(&new_lib, &lib).map_err(io_err)?;
            }
        }
        Ok(SelfUpdate::Swapped)
    }
    .await;
    let _ = std::fs::remove_dir_all(work);
    result
}

/// Starts the checked installer (`msiexec /i <file> /passive`, through `cmd /c start` so it
/// keeps running once the app quits). Logged through [`Runner`]; a user action.
pub async fn start_installer(msi: &Path, log: &CommandLog) -> Result<(), UpdateError> {
    let (program, args) = release::installer_launch(msi);
    Runner::new(program, std::env::temp_dir(), log.clone())
        .run_async(args, Mode::User)
        .await
        .map(|_| ())
        .map_err(|e| UpdateError::Failed(e.to_string()))
}

// git and gh through their own channel

/// A command that updates git or gh, shown before it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateCommand {
    pub program: String,
    pub args: Vec<String>,
    /// False where the app only shows it (Linux: it needs `sudo` in a terminal).
    pub runnable: bool,
}

impl UpdateCommand {
    pub fn display(&self) -> String {
        std::iter::once(self.program.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }
}

fn cmd(program: &str, args: &[&str], runnable: bool) -> UpdateCommand {
    UpdateCommand {
        program: program.into(),
        args: args.iter().map(|a| a.to_string()).collect(),
        runnable,
    }
}

/// How git, gh or Claude Code is updated on `os` (None for the app and josh, which the app
/// installs).
pub fn update_command(tool: Tool, os: Os) -> Option<UpdateCommand> {
    Some(match (tool, os) {
        (Tool::Git, Os::Windows) => cmd("git", &["update-git-for-windows", "-y"], true),
        (Tool::Gh, Os::Windows) => cmd(
            "winget",
            &[
                "upgrade",
                "--id",
                "GitHub.cli",
                "-e",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ],
            true,
        ),
        (Tool::Git, Os::Mac) => cmd("brew", &["upgrade", "git"], true),
        (Tool::Gh, Os::Mac) => cmd("brew", &["upgrade", "gh"], true),
        (Tool::Git, Os::Linux) => cmd("sudo", &["apt", "install", "--only-upgrade", "git"], false),
        (Tool::Gh, Os::Linux) => cmd("sudo", &["apt", "install", "--only-upgrade", "gh"], false),
        (Tool::Claude, _) => cmd("claude", &["update"], true),
        _ => return None,
    })
}

/// How git or gh is installed on `os` when it is missing (the welcome's Install button; None for
/// the app and josh). The winget ids and package names are the ones git-scm.com and
/// cli.github.com give.
pub fn install_command(tool: Tool, os: Os) -> Option<UpdateCommand> {
    let winget = |id: &str| {
        cmd(
            "winget",
            &[
                "install",
                "--id",
                id,
                "-e",
                "--source",
                "winget",
                "--accept-source-agreements",
                "--accept-package-agreements",
            ],
            true,
        )
    };
    Some(match (tool, os) {
        (Tool::Git, Os::Windows) => winget("Git.Git"),
        (Tool::Gh, Os::Windows) => winget("GitHub.cli"),
        (Tool::Git, Os::Mac) => cmd("brew", &["install", "git"], true),
        (Tool::Gh, Os::Mac) => cmd("brew", &["install", "gh"], true),
        (Tool::Git, Os::Linux) => cmd("sudo", &["apt", "install", "git"], false),
        (Tool::Gh, Os::Linux) => cmd("sudo", &["apt", "install", "gh"], false),
        _ => return None,
    })
}

/// Runs a runnable update command (logged; a user action). `git` is the configured git path, so
/// `update-git-for-windows` updates the git the app uses.
pub async fn run_update_command(
    c: &UpdateCommand,
    git: &Path,
    log: &CommandLog,
) -> Result<(), UpdateError> {
    if !c.runnable {
        return Err(UpdateError::Failed(c.display()));
    }
    let program = if c.program == "git" {
        git.to_path_buf()
    } else if c.program == "claude" {
        // `claude.cmd` on some Windows installs: the same lookup AI assistance uses.
        crate::ai::locate::claude(None).unwrap_or_else(|| PathBuf::from("claude"))
    } else {
        PathBuf::from(&c.program)
    };
    Runner::new(program, std::env::temp_dir(), log.clone())
        .run_async(&c.args, Mode::User)
        .await
        .map(|_| ())
        .map_err(|e| UpdateError::Failed(e.to_string()))
}

// At most daily

pub const DAY_SECS: u64 = 24 * 60 * 60;

/// A check is due when none ran yet or the last was a day ago or more.
pub fn check_due(last: Option<u64>, now: u64) -> bool {
    last.is_none_or(|l| now.saturating_sub(l) >= DAY_SECS)
}

/// The file remembering the last check (`<data>/update-check.txt`, seconds since 1970).
pub fn stamp_file() -> Option<PathBuf> {
    crate::app::settings::data_dir().map(|d| d.join("update-check.txt"))
}

pub fn read_stamp(file: &Path) -> Option<u64> {
    std::fs::read_to_string(file).ok()?.trim().parse().ok()
}

pub fn write_stamp(file: &Path, now: u64) {
    if let Some(d) = file.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(file, now.to_string());
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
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
        let file = download_verified(&gh, "o/r", &r, &pick, out.path())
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
            download_verified(&gh, "o/r", &r, &pick, out.path()).wait(),
            Err(UpdateError::ChecksumMismatch {
                asset: "j.zip".into()
            })
        );
        assert!(!out.path().join("j.zip").exists());
        // GitHub's digest is used when there is no .sha256 file; neither means refuse.
        let mut no_sum = pick.clone();
        no_sum.sha_asset = None;
        assert_eq!(
            download_verified(&gh, "o/r", &r, &no_sum, out.path()).wait(),
            Err(UpdateError::NoChecksum("j.zip".into()))
        );
        no_sum.digest = Some(format!("sha256:{}", hex(b"tampered")));
        assert!(
            download_verified(&gh, "o/r", &r, &no_sum, out.path())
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
            &gh,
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
}

#[cfg(test)]
mod offer_tests {
    use super::*;

    fn report(gh: GhState, installed: &str, latest: &str) -> Report {
        Report {
            gh,
            tools: vec![ToolStatus {
                tool: Tool::App,
                installed: Some(installed.into()),
                latest: Some(Release {
                    tag_name: format!("v{latest}"),
                    assets: Vec::new(),
                }),
                latest_note: None,
            }],
        }
    }

    #[test]
    fn offers_a_newer_app_until_it_is_put_off() {
        let r = report(GhState::Ready, "0.1.4", "0.1.5");
        assert_eq!(r.app_update_to_offer(None).as_deref(), Some("0.1.5"));
        assert_eq!(r.app_update_to_offer(Some("0.1.5")), None);
        assert_eq!(
            r.app_update_to_offer(Some("0.1.4")).as_deref(),
            Some("0.1.5")
        );
        assert_eq!(
            report(GhState::Ready, "0.1.5", "0.1.5").app_update_to_offer(None),
            None
        );
        assert_eq!(
            report(GhState::SignedOut, "0.1.4", "0.1.5").app_update_to_offer(None),
            None
        );
    }
}
