//! Parser for the commit list behind the graph: `git log` with a fixed, separator-delimited format.

use super::GitError;

/// Field separator (ASCII unit separator) and record separator (ASCII record separator): neither can
/// appear in a hash, a name, an email, a timestamp or a ref list, and a subject never contains them in
/// practice. A subject that did would only shift its own record, which the parser rejects.
const FS: char = '\u{1f}';
const RS: char = '\u{1e}';

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    pub parents: Vec<String>,
    pub author_name: String,
    pub author_email: String,
    /// Author time, seconds since the Unix epoch.
    pub author_time: i64,
    pub subject: String,
}

/// `--format` producing what [`parse`] reads: `%H %P %an %ae %at %s`.
pub const FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%s%x1e";

/// Arguments for one page of the graph: branches, remotes, tags and HEAD, topological order, `skip`..`skip+count`.
pub fn page_args(skip: usize, count: usize, with_head: bool) -> Vec<String> {
    let mut args: Vec<String> = [
        "-c",
        "core.quotepath=false",
        "log",
        // Branches, remote branches, tags and HEAD: not `--all`, which would also walk private refs
        // other tools keep under refs/ (stash, notes, editor checkpoints).
        "--branches",
        "--remotes",
        "--tags",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if with_head {
        args.push("HEAD".into());
    }
    args.extend([
        "--topo-order".into(),
        "--no-color".into(),
        FORMAT.into(),
        format!("--skip={skip}"),
        format!("--max-count={count}"),
        // Revisions end here, so a file named `HEAD` is never taken for one.
        "--".into(),
    ]);
    args
}

pub fn parse(bytes: &[u8]) -> Result<Vec<Commit>, GitError> {
    let text = String::from_utf8_lossy(bytes);
    let mut out = Vec::new();
    for rec in text.split(RS) {
        let rec = rec.trim_start_matches(['\n', '\r']);
        if rec.is_empty() {
            continue;
        }
        let f: Vec<&str> = rec.split(FS).collect();
        if f.len() != 6 || f[0].len() < 40 {
            return Err(GitError::Parse {
                what: "log",
                detail: rec.chars().take(200).collect(),
            });
        }
        out.push(Commit {
            id: f[0].to_string(),
            parents: f[1]
                .split(' ')
                .filter(|p| !p.is_empty())
                .map(String::from)
                .collect(),
            author_name: f[2].to_string(),
            author_email: f[3].to_string(),
            author_time: f[4].parse().map_err(|_| GitError::Parse {
                what: "log",
                detail: format!("bad time {}", f[4]),
            })?,
            subject: f[5].to_string(),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(c: char) -> String {
        c.to_string().repeat(40)
    }

    #[test]
    fn parses_merges_and_roots() {
        let input = format!(
            "{a}\u{1f}{b} {c}\u{1f}Ann\u{1f}ann@x\u{1f}1700000000\u{1f}Merge it\u{1e}\n\
             {b}\u{1f}\u{1f}Bo B\u{1f}bo@x\u{1f}1600000000\u{1f}root: with | pipes\u{1e}\n",
            a = h('a'),
            b = h('b'),
            c = h('c')
        );
        let c = parse(input.as_bytes()).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].parents, vec![h('b'), h('c')]);
        assert!(c[1].parents.is_empty());
        assert_eq!(c[1].subject, "root: with | pipes");
        assert_eq!(c[1].author_time, 1_600_000_000);
    }

    #[test]
    fn empty_repo_gives_nothing() {
        assert!(parse(b"").unwrap().is_empty());
    }

    #[test]
    fn rejects_short_records() {
        assert!(parse("abc\u{1f}x\u{1e}".as_bytes()).is_err());
    }
}
