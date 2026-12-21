//! Author pictures: GitHub first (by noreply address, then through the user's own `gh`), Gravatar as
//! the fallback, initials when neither has one. Images are fetched once over HTTPS with no credentials
//! and cached on disk; a miss is remembered for a week so it is not asked again every run.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

use crate::git::{Mode, Runner};

/// How long a "no picture" answer is trusted before asking again.
const MISS_TTL: Duration = Duration::from_secs(7 * 24 * 3600);
const SIZE: u32 = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Avatar {
    Loading,
    Image(PathBuf),
    None,
}

/// Where a picture for this email can be looked up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lookup {
    pub email: String,
    /// A commit by this author, for asking GitHub which account made it. Empty for a co-author:
    /// a commit's GitHub author is its primary author, never a co-author.
    pub commit: String,
    /// `owner/repo` when the repository's origin is on GitHub.
    pub github_repo: Option<String>,
}

#[derive(Clone, Default)]
pub struct Avatars {
    state: Arc<Mutex<HashMap<String, Avatar>>>,
}

impl Avatars {
    pub fn get(&self, email: &str) -> Option<Avatar> {
        self.state.lock().ok()?.get(&normalize(email)).cloned()
    }

    /// Marks `email` as loading; returns false when it was already known (nothing to fetch).
    pub fn begin(&self, email: &str) -> bool {
        let Ok(mut map) = self.state.lock() else {
            return false;
        };
        let key = normalize(email);
        if map.contains_key(&key) {
            return false;
        }
        map.insert(key, Avatar::Loading);
        true
    }

    pub fn finish(&self, email: &str, avatar: Avatar) {
        if let Ok(mut map) = self.state.lock() {
            map.insert(normalize(email), avatar);
        }
    }
}

pub fn normalize(email: &str) -> String {
    email.trim().to_lowercase()
}

pub fn cache_dir() -> Option<PathBuf> {
    crate::app::settings::cache_dir().map(|d| d.join("avatars"))
}

/// Resolves and downloads one author's picture, awaited: the download runs on the blocking
/// pool (`offload`), the `gh` call as an async child.
pub async fn resolve(lookup: &Lookup, gh: Option<&Runner>, dir: &Path) -> Avatar {
    let key = hex(&Sha256::digest(normalize(&lookup.email).as_bytes()));
    let image = dir.join(format!("{key}.img"));
    let miss = dir.join(format!("{key}.none"));
    if image.exists() {
        return Avatar::Image(image);
    }
    if fresh(&miss) {
        return Avatar::None;
    }
    let _ = std::fs::create_dir_all(dir);
    let mut urls = Vec::new();
    if let Some(u) = github_noreply_url(&lookup.email) {
        urls.push(u);
    } else if let (Some(gh), Some(repo)) = (gh, &lookup.github_repo)
        && !lookup.commit.is_empty()
        && let Some(u) = github_commit_avatar(gh, repo, &lookup.commit).await
    {
        urls.push(u);
    }
    urls.push(gravatar_url(&lookup.email));
    for url in urls {
        if download_to(url, image.clone()).await {
            return Avatar::Image(image);
        }
    }
    let _ = std::fs::write(&miss, b"");
    Avatar::None
}

fn fresh(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < MISS_TTL)
}

/// `12345+login@users.noreply.github.com` or `login@users.noreply.github.com`.
pub fn github_noreply_url(email: &str) -> Option<String> {
    let local = normalize(email)
        .strip_suffix("@users.noreply.github.com")?
        .to_string();
    match local.split_once('+') {
        Some((id, _)) if id.chars().all(|c| c.is_ascii_digit()) && !id.is_empty() => Some(format!(
            "https://avatars.githubusercontent.com/u/{id}?s={SIZE}"
        )),
        _ if !local.is_empty() => Some(format!("https://github.com/{local}.png?size={SIZE}")),
        _ => None,
    }
}

pub fn gravatar_url(email: &str) -> String {
    let hash = hex(&Sha256::digest(normalize(email).as_bytes()));
    // d=404: answer "not found" rather than a generic picture, so initials show instead.
    format!("https://gravatar.com/avatar/{hash}?s={SIZE}&d=404")
}

/// Asks GitHub, through the user's `gh`, which account authored `commit` and returns its picture URL.
async fn github_commit_avatar(gh: &Runner, repo: &str, commit: &str) -> Option<String> {
    let out = gh
        .run_async(
            [
                "api",
                &format!("repos/{repo}/commits/{commit}"),
                "--jq",
                ".author.avatar_url // empty",
            ],
            Mode::Background,
        )
        .await
        .ok()?;
    let url = String::from_utf8_lossy(&out).trim().to_string();
    url.starts_with("https://")
        .then(|| format!("{url}&s={SIZE}").replacen("?&", "?", 1))
}

/// Downloads `url` into `image` on the blocking pool (ureq has no async form); `true` when a
/// picture was saved.
async fn download_to(url: String, image: PathBuf) -> bool {
    crate::offload::unblock(move || {
        download(&url).is_some_and(|bytes| std::fs::write(&image, bytes).is_ok())
    })
    .await
}

fn download(url: &str) -> Option<Vec<u8>> {
    let mut resp = ureq::get(url).call().ok()?;
    let bytes = resp
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    looks_like_image(&bytes).then_some(bytes)
}

/// PNG, JPEG, GIF or WebP magic bytes: never cache an HTML error page as a picture.
fn looks_like_image(b: &[u8]) -> bool {
    b.starts_with(&[0x89, b'P', b'N', b'G'])
        || b.starts_with(&[0xFF, 0xD8, 0xFF])
        || b.starts_with(b"GIF8")
        || (b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Up to two initials for the fallback circle: "Ann Lee" -> "AL", "bo" -> "B".
pub fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter_map(|w| w.chars().next());
    let first = words.next();
    let last = words.next_back();
    [first, last]
        .into_iter()
        .flatten()
        .flat_map(char::to_uppercase)
        .collect()
}

/// The GitHub account that owns a remote (`https://github.com/owner/repo.git` -> `owner`).
pub fn github_owner_from_url(url: &str) -> Option<String> {
    github_repo_from_url(url).and_then(|r| r.split('/').next().map(str::to_string))
}

/// The key a remote owner's picture is kept under in [`Avatars`] (never a valid email).
pub fn owner_key(owner: &str) -> String {
    format!("github-owner:{}", owner.to_lowercase())
}

/// Downloads a GitHub account's public picture (`github.com/<owner>.png`), cached on disk like
/// author pictures, a miss remembered for a week. Awaited, as [`resolve`].
pub async fn resolve_owner(owner: &str, dir: &Path) -> Avatar {
    let key = hex(&Sha256::digest(owner_key(owner).as_bytes()));
    let image = dir.join(format!("{key}.img"));
    let miss = dir.join(format!("{key}.none"));
    if image.exists() {
        return Avatar::Image(image);
    }
    if fresh(&miss) {
        return Avatar::None;
    }
    let _ = std::fs::create_dir_all(dir);
    if download_to(owner_picture_url(owner), image.clone()).await {
        return Avatar::Image(image);
    }
    let _ = std::fs::write(&miss, b"");
    Avatar::None
}

pub fn owner_picture_url(owner: &str) -> String {
    format!("https://github.com/{owner}.png?size={SIZE}")
}

/// `owner/repo` from a GitHub remote URL (https or ssh), else `None`.
pub fn github_repo_from_url(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url
        .strip_prefix("https://github.com/")
        .or_else(|| url.strip_prefix("http://github.com/"))
        .or_else(|| url.strip_prefix("git@github.com:"))
        .or_else(|| url.strip_prefix("ssh://git@github.com/"))?;
    let rest = rest.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = rest.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    (parts.next().is_none() && !owner.is_empty() && !repo.is_empty())
        .then(|| format!("{owner}/{repo}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;

    #[test]
    fn github_noreply_addresses() {
        assert_eq!(
            github_noreply_url("123+octo@users.noreply.github.com").as_deref(),
            Some("https://avatars.githubusercontent.com/u/123?s=64")
        );
        assert_eq!(
            github_noreply_url(" Octo@Users.Noreply.GitHub.com ").as_deref(),
            Some("https://github.com/octo.png?size=64")
        );
        assert_eq!(github_noreply_url("someone@example.com"), None);
    }

    #[test]
    fn gravatar_hashes_the_normalized_email() {
        // SHA-256 of "test@example.com".
        assert_eq!(
            gravatar_url("  Test@Example.com "),
            "https://gravatar.com/avatar/973dfe463ec85785f5f95af5ba3906eedb2d931c24e69824a89ea65dba4e813b?s=64&d=404"
        );
    }

    #[test]
    fn github_remotes() {
        for url in [
            "https://github.com/Rix-Group/Git-eze.git",
            "https://github.com/Rix-Group/Git-eze",
            "git@github.com:Rix-Group/Git-eze.git",
            "ssh://git@github.com/Rix-Group/Git-eze.git",
        ] {
            assert_eq!(
                github_repo_from_url(url).as_deref(),
                Some("Rix-Group/Git-eze"),
                "{url}"
            );
        }
        assert_eq!(github_repo_from_url("https://gitlab.com/a/b.git"), None);
        for url in [
            "https://github.com/Octo/repo.git",
            "https://github.com/Octo/repo",
            "git@github.com:Octo/repo.git",
            "ssh://git@github.com/Octo/repo.git",
        ] {
            assert_eq!(github_owner_from_url(url).as_deref(), Some("Octo"), "{url}");
        }
        assert_eq!(github_owner_from_url("git@gitlab.com:Octo/repo.git"), None);
        assert_eq!(github_owner_from_url("C:/repos/bare.git"), None);
        assert_eq!(
            owner_picture_url("Octo"),
            "https://github.com/Octo.png?size=64"
        );
        assert_eq!(owner_key("Octo"), "github-owner:octo");
        assert_eq!(github_repo_from_url("https://github.com/a"), None);
    }

    #[test]
    fn initials_and_images() {
        assert_eq!(initials("Ann Marie Lee"), "AL");
        assert_eq!(initials("bo"), "B");
        assert_eq!(initials(""), "");
        assert!(looks_like_image(&[0x89, b'P', b'N', b'G', 0, 0]));
        assert!(!looks_like_image(b"<html>"));
    }

    #[test]
    fn cached_image_and_recent_miss_skip_the_network() {
        let tmp = tempfile::tempdir().unwrap();
        let l = Lookup {
            email: "x@example.com".into(),
            commit: "c".into(),
            github_repo: None,
        };
        let key = hex(&Sha256::digest(b"x@example.com"));
        std::fs::write(tmp.path().join(format!("{key}.none")), b"").unwrap();
        assert_eq!(resolve(&l, None, tmp.path()).wait(), Avatar::None);
        std::fs::write(tmp.path().join(format!("{key}.img")), b"\x89PNG").unwrap();
        assert!(matches!(
            resolve(&l, None, tmp.path()).wait(),
            Avatar::Image(_)
        ));
    }

    #[test]
    fn begin_only_once_per_email() {
        let a = Avatars::default();
        assert!(a.begin("A@x"));
        assert!(!a.begin("a@x "));
        assert_eq!(a.get("a@x"), Some(Avatar::Loading));
    }
}
