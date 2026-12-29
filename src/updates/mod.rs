//! Updates (phase 13c): Git-eze itself, `git`, `gh`, `josh` and the AI programs. Every network call goes through
//! the user's `gh` (`gh release view/download`), except the app's own releases while gh is
//! missing or signed out ([`direct`]). Every spawn goes through [`Runner`] (logged), and
//! nothing is installed until the user confirms in the UI (`ui::tab::updates`).
//!
//! - **Git-eze** comes from the app repository's releases ([`release::APP_REPOS`]),
//!   checked against its published SHA-256. On Windows it is the `.msi` installer, started with
//!   `msiexec /i <file> GITEZE_UPDATE=1` while the app quits ([`self_update`] returns
//!   [`SelfUpdate::Installer`]). On macOS and Linux it is unpacked with the system `tar` and swapped
//!   in for the running program ([`swap_binary`]: the running file is renamed aside and removed
//!   at the next start by [`clean_old_binary`]).
//! - **josh** comes from josh-project/josh's releases into `<data>/tools` ([`install_josh`]).
//! - **git and gh** update through their own channel ([`update_command`]), shown as the exact
//!   command first; on Linux only shown (it needs `sudo`).
//! - Checks run at most once a day ([`check_due`]) and never when `no_update_check` is set.

pub mod commands;
pub mod direct;
pub mod finish;
pub mod notes;
pub mod release;
pub mod version;

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::forge::github::{self, Availability};
use crate::git::{CommandLog, GitError, Mode, Runner};
pub use commands::{UpdateCommand, install_command, run_update_command, update_command};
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
    /// OpenAI's Codex, the other one (`codex update` updates it).
    Codex,
}

impl Tool {
    pub const ALL: [Tool; 6] = [
        Tool::App,
        Tool::Git,
        Tool::Gh,
        Tool::Josh,
        Tool::Claude,
        Tool::Codex,
    ];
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

    /// The new Git-eze version to offer in the window's banner: one is waiting (found
    /// through gh or directly, and fetched the same way), and it is not the version the user put off with "Later".
    pub fn app_update_to_offer(&self, later: Option<&str>) -> Option<String> {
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
    #[error("GitHub could not be reached")]
    Offline,
    /// The minutes until GitHub answers again, when it said.
    #[error("GitHub answers only so many requests an hour without a sign-in")]
    RateLimited(Option<u64>),
    #[error("GitHub sent the download to an address Git-eze does not trust")]
    OtherHost,
    #[error("the download is larger than any release should be")]
    TooLarge,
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
        Tool::Codex => Some(release::CODEX_REPO),
    }
}

/// The programs a check asks for their version, where each was found.
#[derive(Clone, Copy, Debug)]
pub struct Programs<'a> {
    pub git: &'a Path,
    pub gh: &'a Path,
    pub josh: Option<&'a Path>,
    pub claude: Option<&'a Path>,
    pub codex: Option<&'a Path>,
}

impl<'a> Programs<'a> {
    /// Only the two the app needs.
    #[cfg(test)]
    pub fn needed(git: &'a Path, gh: &'a Path) -> Self {
        Self {
            git,
            gh,
            josh: None,
            claude: None,
            codex: None,
        }
    }
}

/// Checks every program: versions with `--version`, latest releases through gh, the app's own
/// directly when gh cannot.
pub async fn check(programs: Programs<'_>, log: &CommandLog, config_dir: Option<&Path>) -> Report {
    let direct = direct::Direct::github();
    check_with(programs, log, config_dir, &direct).await
}

async fn check_with(
    programs: Programs<'_>,
    log: &CommandLog,
    config_dir: Option<&Path>,
    direct: &direct::Direct,
) -> Report {
    let Programs { git, gh, .. } = programs;
    let p = Platform::current();
    let gh_st = gh_state_in(gh, log, config_dir).await;
    let runner = gh_runner_in(gh, &std::env::temp_dir(), log, config_dir);
    // Every tool is asked at once: a slow program or release read holds up no other.
    let runner = &runner;
    let app = &match gh_st {
        GhState::Ready => direct::Source::Gh(runner.clone()),
        _ => direct::Source::Direct(direct.clone(), log.clone()),
    };
    let gh_ref = &gh_st;
    let tools = crate::offload::join_all(Tool::ALL.iter().map(|&tool| async move {
        let optional = |program: Option<&'_ Path>, parse| {
            let program = program.map(Path::to_path_buf);
            async move {
                match program {
                    Some(p) => installed_version(&p, log, parse).await,
                    None => None,
                }
            }
        };
        let installed = match tool {
            Tool::App => Some(env!("CARGO_PKG_VERSION").to_string()),
            Tool::Git => installed_version(git, log, version::parse_git).await,
            Tool::Gh => installed_version(gh, log, version::parse_gh).await,
            Tool::Josh => optional(programs.josh, version::parse_josh).await,
            Tool::Claude => optional(programs.claude, version::parse_claude).await,
            Tool::Codex => optional(programs.codex, version::parse_codex).await,
        };
        let (latest, latest_note) = match (source_repo(tool, p), gh_ref) {
            (None, _) => (None, None),
            _ if tool == Tool::App => match app.latest_app_release().await {
                Ok(Some((_, r))) => (Some(r), None),
                Ok(None) => (None, Some(UpdateError::NoRelease.to_string())),
                Err(e) => (None, Some(e.to_string())),
            },
            (Some(_), GhState::Missing) => (None, Some(UpdateError::GhMissing.to_string())),
            (Some(_), GhState::SignedOut) => (None, Some(UpdateError::GhSignedOut.to_string())),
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

/// Downloads `pick` of `release` into `dir` and checks it against its published
/// SHA-256 (the `.sha256` asset, else GitHub's digest). A mismatched file is deleted.
pub async fn download_verified(
    from: &direct::Source,
    repo: &str,
    release: &Release,
    pick: &Pick,
    dir: &Path,
) -> Result<PathBuf, UpdateError> {
    std::fs::create_dir_all(dir).map_err(io_err)?;
    let tag = &release.tag_name;
    let expected = if let Some(sha) = &pick.sha_asset {
        from.download(repo, tag, sha, dir).await?;
        let text = std::fs::read_to_string(dir.join(sha)).map_err(io_err)?;
        release::parse_sha256_file(&text)
    } else {
        pick.digest.as_deref().and_then(release::parse_digest)
    }
    .ok_or_else(|| UpdateError::NoChecksum(pick.asset.clone()))?;
    from.download(repo, tag, &pick.asset, dir).await?;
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
        let from = direct::Source::Gh(gh.clone());
        let file = download_verified(&from, release::JOSH_REPO, release, &pick, &work).await?;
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
    from: &direct::Source,
    repo: &str,
    release: &Release,
    p: Platform,
    current: &Path,
    work: &Path,
    tar: &Path,
) -> Result<SelfUpdate, UpdateError> {
    let pick = release::pick_app(release, p).ok_or_else(|| UpdateError::NoAsset(p.target()))?;
    let _ = std::fs::remove_dir_all(work);
    let file = download_verified(from, repo, release, &pick, work).await;
    if pick.packing == Packing::Installer {
        // Kept: msiexec reads it after this app has quit.
        return file.map(SelfUpdate::Installer);
    }
    let result = async {
        let file = file?;
        let out = work.join("out");
        let new_name = p.exe(release::APP_PROGRAM);
        let program = unpack_program(tar, &file, &out, &new_name, from.log()).await?;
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

/// Starts the checked installer (`msiexec`, through `cmd /c start` so it
/// keeps running once the app quits). Logged through [`Runner`]; a user action.
pub async fn start_installer(msi: &Path, log: &CommandLog) -> Result<(), UpdateError> {
    let (program, args) = release::installer_launch(msi);
    Runner::new(program, std::env::temp_dir(), log.clone())
        .run_async(args, Mode::User)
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
#[path = "tests.rs"]
mod tests;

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
            report(GhState::SignedOut, "0.1.4", "0.1.5")
                .app_update_to_offer(None)
                .as_deref(),
            Some("0.1.5"),
            "found directly, so it can be fetched directly"
        );
    }
}
