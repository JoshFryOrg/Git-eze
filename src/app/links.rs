//! Links inside commit messages (web addresses, commit ids, `#n` issue numbers) and the
//! GitHub links the app copies. Pure, so they are tested without a window.

use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// A web address, opened in the browser.
    Url(String),
    /// A commit id (7 to 40 hex digits with at least one digit), jumped to in the graph.
    Commit(String),
    /// `#123`: an issue or pull request on the repo's GitHub, when it has one.
    Issue(u64),
    /// `AB#123`: an Azure Boards work item, when the repo is on Azure DevOps.
    WorkItem(u64),
}

/// The links in `text`, with their byte ranges, in order.
pub fn find(text: &str) -> Vec<(Range<usize>, Link)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &text[i..];
        let boundary = i == 0 || !is_word(bytes[i - 1]);
        if boundary && (rest.starts_with("https://") || rest.starts_with("http://")) {
            let mut end = i + rest
                .find(|c: char| c.is_whitespace() || "<>\"'`".contains(c))
                .unwrap_or(rest.len());
            // Sentence punctuation after an address is not part of it, nor a closing bracket
            // without its opening one.
            while end > i {
                let last = bytes[end - 1];
                let count = |c: char| text[i..end].matches(c).count();
                let unbalanced = (last == b')' && count(')') > count('('))
                    || (last == b']' && count(']') > count('['));
                if b".,;:!?".contains(&last) || unbalanced {
                    end -= 1;
                } else {
                    break;
                }
            }
            if end > i + rest.find("://").unwrap_or(0) + 3 {
                out.push((i..end, Link::Url(text[i..end].to_string())));
                i = end;
                continue;
            }
        }
        if boundary && rest.starts_with("AB#") {
            let digits = rest[3..].bytes().take_while(u8::is_ascii_digit).count();
            let end = i + 3 + digits;
            if digits > 0
                && (end == bytes.len() || !is_word(bytes[end]))
                && let Ok(n) = text[i + 3..end].parse()
            {
                out.push((i..end, Link::WorkItem(n)));
                i = end;
                continue;
            }
        }
        if boundary && bytes[i] == b'#' {
            let digits = rest[1..].bytes().take_while(u8::is_ascii_digit).count();
            let end = i + 1 + digits;
            if digits > 0
                && (end == bytes.len() || !is_word(bytes[end]))
                && let Ok(n) = text[i + 1..end].parse()
            {
                out.push((i..end, Link::Issue(n)));
                i = end;
                continue;
            }
        }
        if boundary && bytes[i].is_ascii_hexdigit() {
            let len = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
            let end = i + len;
            let word_ends = end == bytes.len() || !is_word(bytes[end]);
            if (7..=crate::git::oid::MAX_ID_LEN).contains(&len)
                && word_ends
                && text[i..end].bytes().any(|b| b.is_ascii_digit())
            {
                out.push((i..end, Link::Commit(text[i..end].to_ascii_lowercase())));
                i = end;
                continue;
            }
            i = end.max(i + 1);
            continue;
        }
        i += text[i..].chars().next().map_or(1, char::len_utf8);
    }
    out
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'/'
}

/// The GitHub page for `#n` (GitHub sends an issue number that is a pull request on to it).
pub fn issue_url(repo: &str, n: u64) -> String {
    format!("https://github.com/{repo}/issues/{n}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::avatar::github_repo_from_url;
    use crate::git::history::{github_branch_url, github_file_url};

    fn links(t: &str) -> Vec<Link> {
        find(t).into_iter().map(|(_, l)| l).collect()
    }

    #[test]
    fn finds_urls_ids_and_issues() {
        let t = "Fixes #12 (see https://example.com/a_b?x=1). Reverts 1a2b3c4d, \
                 not deadbeef or face, nor #12a. Also (https://x.test/p_(1)) and ab12cd3.";
        assert_eq!(
            links(t),
            vec![
                Link::Issue(12),
                Link::Url("https://example.com/a_b?x=1".into()),
                Link::Commit("1a2b3c4d".into()),
                Link::Url("https://x.test/p_(1)".into()),
                Link::Commit("ab12cd3".into()),
            ]
        );
        let (r, _) = &find("id: 0123456789abcdef0123456789abcdef01234567")[0];
        assert_eq!(r.clone(), 4..44);
        assert!(links("x/1234567 https:// 123456 ünï 9a9a9a9").len() == 1);
    }

    #[test]
    fn github_links_from_https_and_ssh_remotes() {
        for remote in [
            "https://github.com/own-er/re.po.git",
            "git@github.com:own-er/re.po.git",
            "ssh://git@github.com/own-er/re.po",
        ] {
            let repo = github_repo_from_url(remote).unwrap();
            assert_eq!(repo, "own-er/re.po", "{remote}");
            assert_eq!(
                github_file_url(&repo, "abc123", "docs/read me #1.md", Some(7)),
                "https://github.com/own-er/re.po/blob/abc123/docs/read%20me%20%231.md#L7"
            );
        }
        assert_eq!(
            github_branch_url("o/r", "feature/deep/name"),
            "https://github.com/o/r/tree/feature/deep/name"
        );
        assert_eq!(
            github_file_url("o/r", "c", "ä.txt", None),
            "https://github.com/o/r/blob/c/%C3%A4.txt"
        );
        assert_eq!(issue_url("o/r", 5), "https://github.com/o/r/issues/5");
    }

    #[test]
    fn ab_links_are_work_items() {
        assert_eq!(
            links("Fixes AB#42, see #7"),
            vec![Link::WorkItem(42), Link::Issue(7)]
        );
        assert!(links("xAB#4 AB#").is_empty());
    }
}
