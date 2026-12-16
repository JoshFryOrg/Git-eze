//! Releases on GitHub, read through `gh release ... --json`: the parsers, the argument vectors,
//! the platform names and which asset belongs to this computer. Pure, so each is tested on
//! recorded output.
//!
//! **The app's own asset names** (phase 14's packaging publishes these on every release of
//! `Rix-Group/Git-eze`): `git-eze-<version>-<target>.<ext>` holding the program
//! (`git-eze` on macOS and Linux) anywhere inside, with `<target>` the Rust target triple
//! (`x86_64-pc-windows-gnu`, `aarch64-apple-darwin`, `x86_64-unknown-linux-gnu`, ...) and
//! `<ext>` `msi` on Windows (the installer, D14 answered 2026-12-15), `tar.gz` elsewhere; beside
//! it `<asset>.sha256` whose first word is the file's SHA-256 in hex. The version is the tag
//! without its `v`. Releases made before the rename from RustyGit used `rustygit-` and the
//! program `rustygit`; both are still accepted ([`pick_app`], [`APP_PROGRAMS`]).
//! Windows releases are built for the GNU target (mingw-w64, on the Linux runner:
//! `packaging/Dockerfile`), so an MSVC build made locally updates to the GNU one too.

use std::ffi::OsString;
use std::path::Path;

use serde::Deserialize;

use crate::git::GitError;

/// The app's own (private) repository.
pub const APP_REPO: &str = "Rix-Group/Git-eze";
/// Its name before the rename from RustyGit: tried when [`APP_REPO`] is not found, so a build
/// made before the repository was renamed still finds its updates, and the other way round.
pub const OLD_APP_REPO: &str = "Rix-Group/RustyGit";
/// Where the app's releases are looked for, in order.
pub const APP_REPOS: [&str; 2] = [APP_REPO, OLD_APP_REPO];
/// The program's name inside an archive, then its name before the rename.
pub const APP_PROGRAMS: [&str; 2] = ["git-eze", "rustygit"];
/// The asset name prefixes, new then old.
const APP_ASSET_PREFIXES: [&str; 2] = ["git-eze", "rustygit"];
pub const JOSH_REPO: &str = "josh-project/josh";
pub const GH_REPO: &str = "cli/cli";
pub const GIT_FOR_WINDOWS_REPO: &str = "git-for-windows/git";
/// Claude Code's releases (tags like `v2.1.348`), read through gh so the row can say "Up to date".
pub const CLAUDE_REPO: &str = "anthropics/claude-code";
/// Where josh says how to install it where it publishes no binary.
/// Where Claude Code's own install instructions are (shown when it is missing).
pub const CLAUDE_INSTALL_DOCS: &str = "https://docs.claude.com/en/docs/claude-code/setup";
pub const JOSH_INSTALL_DOCS: &str = "https://josh-project.github.io/josh/";

pub const RELEASE_FIELDS: &str = "tagName,assets";

/// One downloadable file of a release.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub name: String,
    /// GitHub's own `sha256:<hex>` of the file, when it recorded one.
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub tag_name: String,
    #[serde(default)]
    pub assets: Vec<Asset>,
}

impl Release {
    pub fn version(&self) -> String {
        super::version::from_tag(&self.tag_name)
    }

    pub fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|a| a.name == name)
    }
}

/// Reads `gh release view --json tagName,assets`.
pub fn parse_release(out: &[u8]) -> Result<Release, GitError> {
    serde_json::from_slice(out).map_err(|e| GitError::Parse {
        what: "gh release view",
        detail: e.to_string(),
    })
}

/// gh's words when a repository has no (published) release yet.
pub fn is_no_release(stderr: &str) -> bool {
    stderr.to_ascii_lowercase().contains("release not found")
}

/// Whether gh's stderr says the repository does not exist (or is not visible to this account),
/// so the next name in [`APP_REPOS`] is tried.
pub fn is_no_repo(stderr: &str) -> bool {
    let s = stderr.to_ascii_lowercase();
    s.contains("could not resolve to a repository") || s.contains("http 404")
}

fn v(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

/// The latest published release (drafts and pre-releases are never "latest").
pub fn view_latest(repo: &str) -> Vec<OsString> {
    v(&["release", "view", "-R", repo, "--json", RELEASE_FIELDS])
}

/// One asset of a release into `dir` (replacing a copy left from an earlier try).
pub fn download(repo: &str, tag: &str, asset: &str, dir: &Path) -> Vec<OsString> {
    let mut a = v(&[
        "release",
        "download",
        tag,
        "-R",
        repo,
        "--pattern",
        asset,
        "--dir",
    ]);
    a.push(dir.as_os_str().to_owned());
    a.push("--clobber".into());
    a
}

/// `tar -xf <archive> -C <dir>`: the system `tar` reads zip (Windows 10+ and macOS bsdtar) and
/// tar.gz everywhere, so no archive crate is needed.
pub fn extract(archive: &Path, dir: &Path) -> Vec<OsString> {
    vec![
        "-xf".into(),
        archive.as_os_str().to_owned(),
        "-C".into(),
        dir.as_os_str().to_owned(),
    ]
}

/// Which computer the app runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows,
    Mac,
    Linux,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Platform {
    pub os: Os,
    /// `x86_64` or `aarch64`.
    pub arch: &'static str,
}

impl Platform {
    pub fn current() -> Self {
        let os = if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Linux
        };
        Self {
            os,
            arch: std::env::consts::ARCH,
        }
    }

    /// The Rust target triple release assets are named by.
    pub fn target(&self) -> String {
        let rest = match self.os {
            Os::Windows => "pc-windows-msvc",
            Os::Mac => "apple-darwin",
            Os::Linux => "unknown-linux-gnu",
        };
        format!("{}-{rest}", self.arch)
    }

    pub fn exe(&self, stem: &str) -> String {
        if self.os == Os::Windows {
            format!("{stem}.exe")
        } else {
            stem.to_string()
        }
    }
}

/// What a picked asset is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packing {
    /// A zip or tar.gz holding the program.
    Archive,
    /// The program itself.
    Bare,
    /// A Windows installer (`.msi`), run with `msiexec`.
    Installer,
}

/// The asset for this computer, and how its SHA-256 is published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub asset: String,
    pub packing: Packing,
    /// `<asset>.sha256`, when the release has one.
    pub sha_asset: Option<String>,
    /// GitHub's recorded digest, the fallback.
    pub digest: Option<String>,
}

fn pick_named(release: &Release, name: &str, packing: Packing) -> Option<Pick> {
    let a = release.asset(name)?;
    let sha = format!("{name}.sha256");
    Some(Pick {
        asset: name.to_string(),
        packing,
        sha_asset: release.asset(&sha).map(|a| a.name.clone()),
        digest: a.digest.clone(),
    })
}

#[cfg(test)]
pub fn pick_named_for_test(release: &Release, name: &str) -> Pick {
    pick_named(release, name, Packing::Archive).expect("asset in release")
}

/// The target the app's own releases are built for on `p`: as [`Platform::target`], except
/// Windows, which is built with the GNU toolchain (`packaging/package.sh`).
pub fn app_target(p: Platform) -> String {
    match p.os {
        Os::Windows => format!("{}-pc-windows-gnu", p.arch),
        _ => p.target(),
    }
}

/// The app's own asset name for `version` on `p` (see the module notes).
#[cfg(test)]
pub fn app_asset(version: &str, p: Platform) -> String {
    asset_with_prefix(APP_ASSET_PREFIXES[0], version, p)
}

fn asset_with_prefix(prefix: &str, version: &str, p: Platform) -> String {
    let ext = if p.os == Os::Windows { "msi" } else { "tar.gz" };
    format!("{prefix}-{version}-{}.{ext}", app_target(p))
}

/// The app's asset for `p`: the new name, else the name releases had before the rename.
pub fn pick_app(release: &Release, p: Platform) -> Option<Pick> {
    let packing = if p.os == Os::Windows {
        Packing::Installer
    } else {
        Packing::Archive
    };
    APP_ASSET_PREFIXES.iter().find_map(|prefix| {
        pick_named(
            release,
            &asset_with_prefix(prefix, &release.version(), p),
            packing,
        )
    })
}

/// `msiexec /i <file> /passive`: the installer with a progress bar and no questions.
pub fn msiexec_args(msi: &Path) -> Vec<OsString> {
    vec!["/i".into(), msi.as_os_str().to_owned(), "/passive".into()]
}

/// How the installer is started so the app can quit while it runs: `cmd /c start "<title>"
/// msiexec ...` returns at once (an argument vector, no shell string from user text).
pub fn installer_launch(msi: &Path) -> (std::path::PathBuf, Vec<OsString>) {
    let mut a: Vec<OsString> = v(&["/c", "start", "Git-eze update", "msiexec"]);
    a.extend(msiexec_args(msi));
    ("cmd".into(), a)
}

/// josh's asset for `p`: `josh-<version>-<target>.zip` on Windows, the bare
/// `josh-<version>-<target>` on macOS (r26.12.04). None for Linux, which josh does not publish.
pub fn pick_josh(release: &Release, p: Platform) -> Option<Pick> {
    let base = format!("josh-{}-{}", release.version(), p.target());
    pick_named(release, &format!("{base}.zip"), Packing::Archive)
        .or_else(|| pick_named(release, &format!("{base}.tar.gz"), Packing::Archive))
        .or_else(|| pick_named(release, &base, Packing::Bare))
}

/// The hex of a `.sha256` file (`<hex>` or `<hex>  <name>`), lower-cased.
pub fn parse_sha256_file(text: &str) -> Option<String> {
    let w = text.split_whitespace().next()?;
    is_hex64(w).then(|| w.to_ascii_lowercase())
}

/// The hex of GitHub's `sha256:<hex>` digest.
pub fn parse_digest(d: &str) -> Option<String> {
    let w = d.trim().strip_prefix("sha256:")?;
    is_hex64(w).then(|| w.to_ascii_lowercase())
}

fn is_hex64(w: &str) -> bool {
    w.len() == 64 && w.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: Platform = Platform {
        os: Os::Windows,
        arch: "x86_64",
    };
    const WIN_ARM: Platform = Platform {
        os: Os::Windows,
        arch: "aarch64",
    };
    const MAC: Platform = Platform {
        os: Os::Mac,
        arch: "aarch64",
    };
    const MAC_INTEL: Platform = Platform {
        os: Os::Mac,
        arch: "x86_64",
    };
    const LINUX: Platform = Platform {
        os: Os::Linux,
        arch: "x86_64",
    };

    fn josh() -> Release {
        parse_release(include_bytes!("fixtures/josh_release.json")).unwrap()
    }

    #[test]
    fn parses_releases() {
        let r = josh();
        assert_eq!(r.tag_name, "r26.12.04");
        assert_eq!(r.version(), "26.12.04");
        assert_eq!(r.assets.len(), 5);
        let gh = parse_release(include_bytes!("fixtures/gh_release.json")).unwrap();
        assert_eq!(gh.version(), "2.107.0");
        assert!(gh.assets.is_empty());
        assert!(parse_release(b"not json").is_err());
        assert!(is_no_release("release not found"));
        assert!(!is_no_release("HTTP 404"));
    }

    #[test]
    fn picks_josh_per_platform() {
        let r = josh();
        let w = pick_josh(&r, WIN).unwrap();
        assert_eq!(w.asset, "josh-26.12.04-x86_64-pc-windows-msvc.zip");
        assert_eq!(w.packing, Packing::Archive);
        assert_eq!(
            w.sha_asset.as_deref(),
            Some("josh-26.12.04-x86_64-pc-windows-msvc.zip.sha256")
        );
        assert_eq!(
            pick_josh(&r, WIN_ARM).unwrap().asset,
            "josh-26.12.04-aarch64-pc-windows-msvc.zip"
        );
        let m = pick_josh(&r, MAC).unwrap();
        assert_eq!(m.asset, "josh-26.12.04-aarch64-apple-darwin");
        assert_eq!(m.packing, Packing::Bare);
        assert_eq!(m.sha_asset, None, "only GitHub's digest for this one");
        assert!(m.digest.is_some());
        assert_eq!(pick_josh(&r, MAC_INTEL), None);
        assert_eq!(pick_josh(&r, LINUX), None);
    }

    #[test]
    fn app_asset_names() {
        assert_eq!(
            app_asset("0.2.0", WIN),
            "git-eze-0.2.0-x86_64-pc-windows-gnu.msi"
        );
        assert_eq!(
            app_asset("0.2.0", WIN_ARM),
            "git-eze-0.2.0-aarch64-pc-windows-gnu.msi"
        );
        assert_eq!(
            app_asset("0.2.0", MAC),
            "git-eze-0.2.0-aarch64-apple-darwin.tar.gz"
        );
        assert_eq!(
            app_asset("0.2.0", LINUX),
            "git-eze-0.2.0-x86_64-unknown-linux-gnu.tar.gz"
        );
        let r = Release {
            tag_name: "v0.2.0".into(),
            assets: vec![
                Asset {
                    name: "rustygit-0.2.0-x86_64-pc-windows-gnu.msi".into(),
                    digest: None,
                },
                Asset {
                    name: "rustygit-0.2.0-x86_64-pc-windows-gnu.msi.sha256".into(),
                    digest: None,
                },
                Asset {
                    name: "rustygit-0.2.0-x86_64-pc-windows-gnu.zip".into(),
                    digest: None,
                },
            ],
        };
        let w = pick_app(&r, WIN).unwrap();
        assert_eq!(w.packing, Packing::Installer);
        assert_eq!(
            w.sha_asset.as_deref(),
            Some("rustygit-0.2.0-x86_64-pc-windows-gnu.msi.sha256")
        );
        assert_eq!(pick_app(&r, LINUX), None);
    }

    #[test]
    fn new_asset_name_is_picked_before_the_old_one() {
        let asset = |name: &str| Asset {
            name: name.into(),
            digest: None,
        };
        let r = Release {
            tag_name: "v0.3.0".into(),
            assets: vec![
                asset("rustygit-0.3.0-x86_64-unknown-linux-gnu.tar.gz"),
                asset("git-eze-0.3.0-x86_64-unknown-linux-gnu.tar.gz"),
                asset("git-eze-0.3.0-x86_64-unknown-linux-gnu.tar.gz.sha256"),
            ],
        };
        let l = pick_app(&r, LINUX).unwrap();
        assert_eq!(l.asset, "git-eze-0.3.0-x86_64-unknown-linux-gnu.tar.gz");
        assert_eq!(pick_app(&r, WIN), None);
    }

    #[test]
    fn a_missing_repository_is_told_apart() {
        assert!(is_no_repo(
            "GraphQL: Could not resolve to a Repository with the name 'Rix-Group/Git-eze'. (repository)"
        ));
        assert!(is_no_repo(
            "HTTP 404: Not Found (https://api.github.com/repos/x/y/releases/latest)"
        ));
        assert!(!is_no_repo("release not found"));
    }

    /// The targets `packaging/package.sh` builds are exactly the ones the updater asks for.
    #[test]
    fn package_script_targets_match_the_updater() {
        let script = include_str!("../../packaging/package.sh");
        let line = script
            .lines()
            .find_map(|l| l.strip_prefix("TARGETS=\""))
            .expect("TARGETS line");
        let built: Vec<&str> = line.trim_end_matches('"').split_whitespace().collect();
        let released = [
            Platform {
                os: Os::Linux,
                arch: "x86_64",
            },
            Platform {
                os: Os::Linux,
                arch: "aarch64",
            },
            Platform {
                os: Os::Windows,
                arch: "x86_64",
            },
        ];
        let wanted: Vec<String> = released.iter().map(|p| app_target(*p)).collect();
        assert_eq!(built, wanted);
        // The script names each asset git-eze-$version-$t.<ext>, as app_asset does.
        assert!(script.contains("name=\"git-eze-$version-$t\""));
        assert!(script.contains("asset=\"$name.msi\""));
        assert!(script.contains("asset=\"$name.tar.gz\""));
        assert!(script.contains("sha256sum \"$asset\" > \"$asset.sha256\""));
    }

    #[test]
    fn reads_checksums() {
        let h = "E97538EBA02F91EB1D66A55D7562468189861F0021B91F348249663EFC5A893D";
        assert_eq!(
            parse_sha256_file(&format!("{h}  josh.zip\n")),
            Some(h.to_ascii_lowercase())
        );
        assert_eq!(parse_sha256_file(h), Some(h.to_ascii_lowercase()));
        assert_eq!(parse_sha256_file("abc"), None);
        assert_eq!(parse_sha256_file(""), None);
        assert_eq!(
            parse_digest(&format!("sha256:{h}")),
            Some(h.to_ascii_lowercase())
        );
        assert_eq!(parse_digest(h), None);
    }

    #[test]
    fn argument_vectors() {
        let s = |v: Vec<OsString>| -> Vec<String> {
            v.into_iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            s(view_latest("cli/cli")),
            [
                "release",
                "view",
                "-R",
                "cli/cli",
                "--json",
                "tagName,assets"
            ]
        );
        assert_eq!(
            s(download("o/r", "v1", "a.zip", Path::new("d"))),
            [
                "release",
                "download",
                "v1",
                "-R",
                "o/r",
                "--pattern",
                "a.zip",
                "--dir",
                "d",
                "--clobber"
            ]
        );
        assert_eq!(
            s(extract(Path::new("a.zip"), Path::new("out"))),
            ["-xf", "a.zip", "-C", "out"]
        );
        assert_eq!(
            s(msiexec_args(Path::new("r.msi"))),
            ["/i", "r.msi", "/passive"]
        );
        let (p, a) = installer_launch(Path::new("r.msi"));
        assert_eq!(p, std::path::PathBuf::from("cmd"));
        assert_eq!(
            s(a),
            [
                "/c",
                "start",
                "Git-eze update",
                "msiexec",
                "/i",
                "r.msi",
                "/passive"
            ]
        );
    }
}
