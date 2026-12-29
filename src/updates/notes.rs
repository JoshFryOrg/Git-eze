//! What changed between the version installed and the newest: the release descriptions each
//! program's maker writes on GitHub, read only when the user asks ("What's new").

use std::ffi::OsString;

use serde::Deserialize;

use super::direct::Source;
use super::{UpdateError, version};
use crate::git::{GitError, Mode};

/// One published release's description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub version: String,
    /// Markdown, as its maker wrote it.
    pub body: String,
}

/// Pages of a hundred releases asked for at most: Codex publishes several trial versions a day
/// between two real ones.
const MAX_PAGES: usize = 5;
/// Versions shown at most, newest first; the page links to the rest.
const MAX_NOTES: usize = 15;
/// Markdown shown at most, so a long absence does not make a page that is slow to draw.
const MAX_TEXT: usize = 120_000;

/// Descriptions only: the same releases with their file lists are megabytes.
const QUERY: &str = "query($owner:String!,$name:String!,$after:String){repository(owner:$owner,name:$name)\
{releases(first:100,after:$after,orderBy:{field:CREATED_AT,direction:DESC})\
{nodes{tagName isDraft isPrerelease description} pageInfo{endCursor hasNextPage}}}}";

/// `gh api graphql ...` for one page of `repo`'s releases.
fn page_args(repo: &str, after: Option<&str>) -> Vec<OsString> {
    let (owner, name) = repo.split_once('/').unwrap_or((repo, ""));
    let mut a: Vec<OsString> = vec!["api".into(), "graphql".into()];
    let mut field = |k: &str, v: &str| a.extend(["-f".into(), format!("{k}={v}").into()]);
    field("query", QUERY);
    field("owner", owner);
    field("name", name);
    if let Some(after) = after {
        field("after", after);
    }
    a
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Node {
    #[serde(alias = "tag_name")]
    tag_name: String,
    #[serde(default, alias = "draft")]
    is_draft: bool,
    #[serde(default, alias = "prerelease")]
    is_prerelease: bool,
    #[serde(default, alias = "body")]
    description: Option<String>,
}

impl Node {
    fn note(self) -> Option<Note> {
        (!self.is_draft && !self.is_prerelease).then(|| Note {
            version: version::from_tag(&self.tag_name),
            body: without_checksums(&self.description.unwrap_or_default()),
        })
    }
}

/// `body` without its table of file checksums (Git for Windows ends with one): they are for whoever
/// downloads a file by hand.
fn without_checksums(body: &str) -> String {
    let mut in_table = false;
    let mut kept = Vec::new();
    for line in body.lines() {
        let row = line.contains('|');
        in_table = row && (in_table || line.to_ascii_lowercase().contains("sha-256"));
        if !in_table {
            kept.push(line);
        }
    }
    kept.join("\n").trim().to_string()
}

fn unreadable(e: impl ToString) -> UpdateError {
    UpdateError::from(GitError::Parse {
        what: "the releases",
        detail: e.to_string(),
    })
}

/// One page's published releases, and where the next page starts.
fn parse_page(out: &[u8]) -> Result<(Vec<Note>, Option<String>), UpdateError> {
    let mut v: serde_json::Value = serde_json::from_slice(out).map_err(unreadable)?;
    let mut page = v["data"]["repository"]["releases"].take();
    let nodes: Vec<Node> = serde_json::from_value(page["nodes"].take()).map_err(unreadable)?;
    let info = &page["pageInfo"];
    let next = info["endCursor"]
        .as_str()
        .filter(|_| info["hasNextPage"] == true)
        .map(String::from);
    Ok((nodes.into_iter().filter_map(Node::note).collect(), next))
}

/// The GitHub API's own list of releases (`updates::direct`).
pub(super) fn parse_list(out: &[u8]) -> Result<Vec<Note>, UpdateError> {
    let nodes: Vec<Node> = serde_json::from_slice(out).map_err(unreadable)?;
    Ok(nodes.into_iter().filter_map(Node::note).collect())
}

/// Of `all`, those the user does not have yet, newest first; with nothing newer (or nothing
/// installed), the newest alone.
fn wanted(mut all: Vec<Note>, installed: Option<&str>, latest: &str) -> Vec<Note> {
    all.retain(|n| !version::is_newer(latest, &n.version));
    all.sort_by(|a, b| version::compare(&b.version, &a.version));
    let new = installed.map_or(0, |i| {
        all.iter()
            .take_while(|n| version::is_newer(i, &n.version))
            .count()
    });
    all.truncate(new.clamp(1, MAX_NOTES));
    all
}

/// The notes to show for a program on `installed`, whose newest is `latest`.
pub async fn read(
    from: &Source,
    repo: &str,
    installed: Option<&str>,
    latest: &str,
) -> Result<Vec<Note>, UpdateError> {
    let gh = match from {
        Source::Gh(gh) => gh,
        Source::Direct(d, _) => {
            let (d, repo) = (d.clone(), repo.to_string());
            let all = crate::offload::unblock(move || d.notes(&repo)).await?;
            return Ok(wanted(all, installed, latest));
        }
    };
    // Read back as far as the version installed, or the newest where nothing older is asked for.
    let upto = installed
        .filter(|i| version::is_newer(i, latest))
        .unwrap_or(latest);
    let (mut all, mut after) = (Vec::new(), None::<String>);
    for _ in 0..MAX_PAGES {
        let out = gh
            .run_async(page_args(repo, after.as_deref()), Mode::Background)
            .await?;
        let (notes, next) = parse_page(&out)?;
        let reached = notes.iter().any(|n| !version::is_newer(upto, &n.version));
        all.extend(notes);
        after = next;
        if reached || after.is_none() {
            break;
        }
    }
    Ok(wanted(all, installed, latest))
}

/// The page of `repo`'s releases.
pub fn all_url(repo: &str) -> String {
    format!("https://github.com/{repo}/releases")
}

/// `notes` as one Markdown text, a heading per version; `none` stands for an empty description.
pub fn text(notes: &[Note], none: &str) -> String {
    let mut out = String::new();
    for n in notes {
        let body = if n.body.is_empty() { none } else { &n.body };
        if !out.is_empty() && out.len() + body.len() > MAX_TEXT {
            break;
        }
        let end = body.floor_char_boundary(MAX_TEXT);
        out.push_str(&format!("# {}\n\n{}\n\n", n.version, &body[..end]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(v: &str) -> Note {
        Note {
            version: v.into(),
            body: format!("in {v}"),
        }
    }

    fn versions(n: &[Note]) -> Vec<&str> {
        n.iter().map(|n| n.version.as_str()).collect()
    }

    #[test]
    fn every_version_missed_is_shown_newest_first() {
        let all = || ["1.2.0", "1.4.0", "1.1.0", "1.3.0"].map(note).to_vec();
        let got = wanted(all(), Some("1.1.0"), "1.3.0");
        assert_eq!(versions(&got), ["1.3.0", "1.2.0"], "none past the latest");
        assert_eq!(versions(&wanted(all(), Some("1.3.0"), "1.3.0")), ["1.3.0"]);
        assert_eq!(versions(&wanted(all(), None, "1.3.0")), ["1.3.0"]);
        let many: Vec<Note> = (0..40).map(|i| note(&format!("1.{i}"))).collect();
        assert_eq!(wanted(many, Some("1.0"), "1.39").len(), MAX_NOTES);
        assert_eq!(wanted(Vec::new(), Some("1"), "2"), []);
    }

    #[test]
    fn trial_versions_and_drafts_are_left_out() {
        let page = br###"{"data":{"repository":{"releases":{"nodes":[
            {"tagName":"rust-v0.181.0-alpha.34","isDraft":false,"isPrerelease":true,"description":"x"},
            {"tagName":"rust-v0.180.0","isDraft":false,"isPrerelease":false,"description":"## New\n"},
            {"tagName":"rust-v0.179.0","isDraft":true,"isPrerelease":false,"description":null}],
            "pageInfo":{"endCursor":"abc","hasNextPage":true}}}}}"###;
        let (notes, next) = parse_page(page).unwrap();
        assert_eq!(versions(&notes), ["0.180.0"]);
        assert_eq!(notes[0].body, "## New");
        assert_eq!(next.as_deref(), Some("abc"));
        assert!(parse_page(b"{}").is_err());
        let list = br#"[{"tag_name":"v1.0","draft":false,"prerelease":false,"body":"b"},
            {"tag_name":"v1.1-rc1","draft":false,"prerelease":true,"body":null}]"#;
        assert_eq!(versions(&parse_list(list).unwrap()), ["1.0"]);
    }

    #[test]
    fn a_table_of_checksums_is_left_out_and_no_other() {
        let body =
            "Fixed.\r\n\r\nFilename | SHA-256\r\n-------- | -------\r\nGit.exe | 4666c0\r\n\r\nEnd";
        assert_eq!(without_checksums(body), "Fixed.\n\n\nEnd");
        let other = "| Old | New |\n| --- | --- |\n| a | b |";
        assert_eq!(without_checksums(other), other);
    }

    #[test]
    fn a_page_names_its_repository_and_start() {
        let a: Vec<String> = page_args("openai/codex", Some("abc"))
            .into_iter()
            .map(|a| a.into_string().unwrap())
            .collect();
        assert_eq!(a[..2], ["api", "graphql"]);
        for f in ["owner=openai", "name=codex", "after=abc"] {
            assert!(a.iter().any(|x| x == f), "{f}");
        }
        assert!(!page_args("a/b", None).iter().any(|x| {
            let x = x.to_string_lossy();
            x.starts_with("after=")
        }));
    }

    #[test]
    fn the_text_has_a_heading_per_version_and_an_end() {
        let mut empty = note("1.1");
        empty.body.clear();
        assert_eq!(
            text(&[note("1.2"), empty], "Nothing."),
            "# 1.2\n\nin 1.2\n\n# 1.1\n\nNothing.\n\n"
        );
        let mut long = note("1.0");
        long.body = "é".repeat(MAX_TEXT);
        let t = text(&[long, note("0.9")], "");
        assert!(t.len() < MAX_TEXT + 20 && !t.contains("0.9"));
    }
}
