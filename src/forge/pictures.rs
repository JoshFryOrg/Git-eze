//! Pictures in pull request and issue bodies and comments (decisions/pr-and-issue-views.md D1):
//! fetched through the provider's own command-line program (`gh api`, `glab api`) so private
//! attachments show, never by the app's own network. This module is the pure part: which
//! addresses a provider's program owns, the argument vectors, the size caps, the image types
//! that may be decoded, and the disk cache. A picture on any other host stays a link.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

/// The most bytes one picture may have; a bigger answer stays a link.
pub const MAX_PICTURE_BYTES: usize = 10 * 1024 * 1024;
/// The most bytes the picture cache keeps on disk; the oldest files go first.
pub const CACHE_CAP_BYTES: u64 = 200 * 1024 * 1024;

/// The image types that are decoded; anything else (SVG, HTML error pages) is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl Kind {
    pub fn ext(self) -> &'static str {
        match self {
            Kind::Png => "png",
            Kind::Jpeg => "jpg",
            Kind::Gif => "gif",
            Kind::Webp => "webp",
        }
    }
}

/// The image type from the first bytes (never the address or a header).
pub fn sniff(b: &[u8]) -> Option<Kind> {
    if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(Kind::Png)
    } else if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(Kind::Jpeg)
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some(Kind::Gif)
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some(Kind::Webp)
    } else {
        None
    }
}

/// Why fetched bytes are not shown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    TooBig,
    NotAPicture,
}

/// Checks a fetched answer: at most [`MAX_PICTURE_BYTES`], and a known image type.
pub fn accept(bytes: &[u8]) -> Result<Kind, Refused> {
    if bytes.len() > MAX_PICTURE_BYTES {
        return Err(Refused::TooBig);
    }
    sniff(bytes).ok_or(Refused::NotAPicture)
}

/// The host of an `https://` address, lower case; `None` for anything else (`http://` too:
/// a provider's program is never asked for a plain-text address).
fn https_host(url: &str) -> Option<(String, &str)> {
    let rest = url.strip_prefix("https://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = &rest[..end];
    if host.is_empty() || host.contains(['@', ':']) {
        return None;
    }
    Some((host.to_ascii_lowercase(), &rest[end..]))
}

/// Whether `gh` owns this picture: GitHub's attachment and image hosts.
pub fn github_owns(url: &str) -> bool {
    let Some((host, path)) = https_host(url) else {
        return false;
    };
    match host.as_str() {
        "github.com" => path.starts_with("/user-attachments/") || path.contains("/assets/"),
        "user-images.githubusercontent.com"
        | "private-user-images.githubusercontent.com"
        | "raw.githubusercontent.com"
        | "avatars.githubusercontent.com" => true,
        _ => false,
    }
}

/// `gh api` for one picture: a GET of the full address, which gh signs in for GitHub's own
/// hosts and follows to the stored file.
pub fn github_args(url: &str) -> Vec<String> {
    ["api", "--method", "GET", url]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// The most branch / path splits tried for one file picture (a branch name may hold `/`).
const MAX_REF_SPLITS: usize = 4;

/// A picture that is a file in a repository (`raw.githubusercontent.com/o/r/<ref>/<path>`, or
/// `github.com/o/r/raw|blob/<ref>/<path>`): `gh api` calls for the contents API, one per way of
/// splitting the branch from the path, shortest branch first. gh signs in only to its API host,
/// so a private repository's raw address answers 404 (checked against GitHub, 2026-12-21).
/// Empty for any other address.
pub fn github_file_tries(url: &str) -> Vec<Vec<String>> {
    let Some((host, path)) = https_host(url) else {
        return Vec::new();
    };
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    let rest = match (host.as_str(), parts.as_slice()) {
        ("raw.githubusercontent.com", [o, r, rest @ ..]) => Some((o, r, rest)),
        ("github.com", [o, r, kind, rest @ ..]) if *kind == "raw" || *kind == "blob" => {
            Some((o, r, rest))
        }
        _ => None,
    };
    let Some((owner, repo, rest)) = rest else {
        return Vec::new();
    };
    let ok = |s: &str| s != "." && s != ".." && !s.contains('\\');
    if rest.len() < 2 || !rest.iter().all(|s| ok(s)) || !ok(owner) || !ok(repo) {
        return Vec::new();
    }
    // `refs/heads/<name>/...` names the branch whole.
    let (rest, fixed) = match rest {
        ["refs", "heads", tail @ ..] if tail.len() >= 2 => (tail, true),
        _ => (rest, false),
    };
    (1..rest.len())
        .take(if fixed {
            rest.len() - 1
        } else {
            MAX_REF_SPLITS
        })
        .map(|k| {
            let (r, p) = (rest[..k].join("/"), rest[k..].join("/"));
            [
                "api",
                "--method",
                "GET",
                "-H",
                "Accept: application/vnd.github.raw",
                &format!("repos/{owner}/{repo}/contents/{p}?ref={r}"),
            ]
            .iter()
            .map(|s| s.to_string())
            .collect()
        })
        .collect()
}

/// The GitLab API path of an upload in project `repo` on `host`, for `glab api`: from
/// `https://host/group/proj/uploads/<secret>/<file>`, `https://host/-/project/<id>/uploads/...`
/// or the relative `/uploads/<secret>/<file>` GitLab writes in bodies. `None` for any other
/// address (another host, another project's page, anything that is not an upload).
pub fn gitlab_upload_path(host: &str, repo: &str, url: &str) -> Option<String> {
    let path = if url.starts_with("/uploads/") {
        url.to_string()
    } else {
        let (h, path) = https_host(url)?;
        if !h.eq_ignore_ascii_case(host) {
            return None;
        }
        let own = format!("/{repo}/uploads/");
        let any = path.find("/uploads/")?;
        let before = &path[..any];
        let numbered = before
            .strip_prefix("/-/project/")
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()));
        if !path.starts_with(&own) && !numbered {
            return None;
        }
        path[any..].to_string()
    };
    let path = path.split(['?', '#']).next().unwrap_or_default();
    let rest = path.strip_prefix("/uploads/")?;
    let (secret, file) = rest.split_once('/')?;
    let ok = |s: &str| !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\']);
    if !ok(secret) || !ok(file) || !secret.bytes().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    Some(format!(
        "projects/{}/uploads/{secret}/{file}",
        repo.replace('/', "%2F")
    ))
}

/// `glab api` for one upload's API path.
pub fn gitlab_args(api_path: &str) -> Vec<String> {
    vec!["api".into(), api_path.into()]
}

/// One picture's state this session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picture {
    Loading,
    /// On disk, in the cache.
    Ready(PathBuf),
    /// Not fetched (refused, too big, not a picture, or the program failed): stays a link.
    Failed,
}

/// The pictures asked for this session, by address; shared by the views of one tab.
#[derive(Clone, Default)]
pub struct Store {
    state: Arc<Mutex<HashMap<String, Picture>>>,
}

impl Store {
    pub fn get(&self, url: &str) -> Option<Picture> {
        self.state.lock().ok()?.get(url).cloned()
    }

    /// The file of a fetched picture.
    pub fn ready(&self, url: &str) -> Option<PathBuf> {
        match self.get(url)? {
            Picture::Ready(p) => Some(p),
            _ => None,
        }
    }

    /// Marks `url` as loading; false when it was already asked for.
    pub fn begin(&self, url: &str) -> bool {
        let Ok(mut map) = self.state.lock() else {
            return false;
        };
        if map.contains_key(url) {
            return false;
        }
        map.insert(url.to_string(), Picture::Loading);
        true
    }

    pub fn finish(&self, url: &str, p: Picture) {
        if let Ok(mut map) = self.state.lock() {
            map.insert(url.to_string(), p);
        }
    }
}

/// The cache folder for pictures, under the app's cache folder (`GIT_EZE_CACHE_DIR`).
pub fn cache_dir() -> Option<PathBuf> {
    crate::app::settings::cache_dir().map(|d| d.join("pictures"))
}

fn key(url: &str) -> String {
    Sha256::digest(url.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The cached file for `url`, if one was saved before. Disk work.
pub fn cached(dir: &Path, url: &str) -> Option<PathBuf> {
    let k = key(url);
    [Kind::Png, Kind::Jpeg, Kind::Gif, Kind::Webp]
        .iter()
        .map(|kind| dir.join(format!("{k}.{}", kind.ext())))
        .find(|p| p.is_file())
}

/// Saves a checked picture and trims the cache to `cap` bytes. Disk work.
pub fn save(dir: &Path, url: &str, bytes: &[u8], cap: u64) -> std::io::Result<PathBuf> {
    let kind = accept(bytes).map_err(|e| std::io::Error::other(format!("{e:?}")))?;
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.{}", key(url), kind.ext()));
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &path)?;
    prune(dir, cap, &path);
    Ok(path)
}

/// Removes the oldest files until the folder holds at most `cap` bytes; `keep` stays.
pub fn prune(dir: &Path, cap: u64, keep: &Path) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, PathBuf)> = read
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            if !m.is_file() {
                return None;
            }
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    files.sort();
    for (_, len, path) in files {
        if total <= cap {
            break;
        }
        if path != keep && std::fs::remove_file(&path).is_ok() {
            total -= len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0];

    #[test]
    fn only_known_image_types_are_accepted() {
        assert_eq!(accept(PNG), Ok(Kind::Png));
        assert_eq!(accept(&[0xFF, 0xD8, 0xFF, 0xE0]), Ok(Kind::Jpeg));
        assert_eq!(accept(b"GIF89a.."), Ok(Kind::Gif));
        assert_eq!(accept(b"RIFF\0\0\0\0WEBPVP8 "), Ok(Kind::Webp));
        assert_eq!(accept(b"<svg xmlns="), Err(Refused::NotAPicture));
        assert_eq!(accept(b"<!DOCTYPE html>"), Err(Refused::NotAPicture));
        let mut big = PNG.to_vec();
        big.resize(MAX_PICTURE_BYTES + 1, 0);
        assert_eq!(accept(&big), Err(Refused::TooBig));
    }

    #[test]
    fn github_owns_only_its_picture_hosts() {
        for yes in [
            "https://github.com/user-attachments/assets/0a1b-2c3d",
            "https://github.com/o/r/assets/1/abc",
            "https://private-user-images.githubusercontent.com/1/2.png?jwt=x",
            "https://user-images.githubusercontent.com/1/2.png",
            "https://raw.githubusercontent.com/o/r/main/a.png",
        ] {
            assert!(github_owns(yes), "{yes}");
        }
        for no in [
            "http://github.com/user-attachments/assets/x",
            "https://github.com/o/r/pull/1",
            "https://github.com.evil.test/user-attachments/assets/x",
            "https://evil.test/github.com/user-attachments/assets/x",
            "https://user@github.com/user-attachments/assets/x",
            "https://img.shields.io/badge/x.svg",
            "/uploads/abc/a.png",
        ] {
            assert!(!github_owns(no), "{no}");
        }
        assert_eq!(
            github_args("https://github.com/user-attachments/assets/x"),
            [
                "api",
                "--method",
                "GET",
                "https://github.com/user-attachments/assets/x"
            ]
        );
    }

    #[test]
    fn gitlab_uploads_become_api_paths() {
        let want = Some("projects/g%2Fsub%2Fp/uploads/abc123/shot.png".to_string());
        assert_eq!(
            gitlab_upload_path("gitlab.com", "g/sub/p", "/uploads/abc123/shot.png"),
            want
        );
        assert_eq!(
            gitlab_upload_path(
                "gitlab.com",
                "g/sub/p",
                "https://gitlab.com/g/sub/p/uploads/abc123/shot.png?x=1"
            ),
            want
        );
        assert_eq!(
            gitlab_upload_path(
                "gitlab.com",
                "g/sub/p",
                "https://gitlab.com/-/project/42/uploads/abc123/shot.png"
            ),
            want
        );
        for no in [
            "https://other.test/g/sub/p/uploads/abc123/shot.png",
            "https://gitlab.com/other/proj/uploads/abc123/shot.png",
            "https://gitlab.com/g/sub/p/-/raw/main/a.png",
            "/uploads/abc123/../x",
            "/uploads/../abc/x.png",
            "/uploads/abc123",
            "http://gitlab.com/g/sub/p/uploads/abc123/shot.png",
        ] {
            assert_eq!(
                gitlab_upload_path("gitlab.com", "g/sub/p", no),
                None,
                "{no}"
            );
        }
        assert_eq!(
            gitlab_args("projects/1/uploads/a/b"),
            ["api", "projects/1/uploads/a/b"]
        );
    }

    #[test]
    fn the_cache_saves_finds_and_keeps_under_its_cap() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("pictures");
        let mut a = PNG.to_vec();
        a.resize(600, 1);
        let first = save(&dir, "https://e.test/a", &a, 1000).unwrap();
        assert_eq!(cached(&dir, "https://e.test/a"), Some(first.clone()));
        assert!(save(&dir, "https://e.test/html", b"<html>", 1000).is_err());
        assert_eq!(cached(&dir, "https://e.test/html"), None);
        // A second picture over the cap pushes the older one out, never itself.
        std::thread::sleep(std::time::Duration::from_millis(20));
        let second = save(&dir, "https://e.test/b", &a, 1000).unwrap();
        assert!(second.is_file());
        assert_eq!(cached(&dir, "https://e.test/a"), None);
    }

    #[test]
    fn the_store_asks_once() {
        let s = Store::default();
        assert!(s.begin("u"));
        assert!(!s.begin("u"));
        assert_eq!(s.ready("u"), None);
        s.finish("u", Picture::Ready("p.png".into()));
        assert_eq!(s.ready("u"), Some(PathBuf::from("p.png")));
    }

    #[test]
    fn a_repository_file_picture_goes_through_the_contents_api() {
        let t = github_file_tries("https://raw.githubusercontent.com/o/r/feature/x/pic.png?t=1");
        let last = |v: &Vec<String>| v.last().cloned().unwrap_or_default();
        assert_eq!(
            t.iter().map(last).collect::<Vec<_>>(),
            vec![
                "repos/o/r/contents/x/pic.png?ref=feature",
                "repos/o/r/contents/pic.png?ref=feature/x",
            ]
        );
        assert!(t[0].contains(&"Accept: application/vnd.github.raw".to_string()));
        assert_eq!(
            github_file_tries("https://github.com/o/r/blob/main/docs/a.png")
                .iter()
                .map(last)
                .next(),
            Some("repos/o/r/contents/docs/a.png?ref=main".to_string())
        );
        assert!(github_file_tries("https://github.com/user-attachments/assets/x").is_empty());
        assert!(github_file_tries("https://raw.githubusercontent.com/o/r/main").is_empty());
        assert!(
            github_file_tries("https://raw.githubusercontent.com/o/r/main/../x.png").is_empty()
        );
        assert!(github_file_tries("https://evil.test/o/r/main/x.png").is_empty());
    }
}
