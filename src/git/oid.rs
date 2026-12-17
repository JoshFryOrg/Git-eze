//! Object ids and the repository's object format.
//!
//! Git names objects with a hash chosen at `git init --object-format=` and fixed for the
//! repository's life: SHA-1 (40 hex digits) or, since git 2.29, SHA-256 (64), and git may add
//! more (maintainer's request, 2026-12-15: "be ready for future formats"). So nothing in the app
//! assumes an id's length or a fixed set of formats: parsers take ids as git printed them, checks
//! accept any even hex length in [`MIN_ID_LEN`]..=[`MAX_ID_LEN`] ([`is_full_id`]), and anything
//! needing the repository's own length (the null id) reads it from [`ObjectFormat::hex_len`],
//! which `Repo::open` learns from git. The format's *name* decides nothing except a feature known
//! not to work with it ([`ObjectFormat::is_sha1`] gates those). During a SHA-1 to SHA-256 interop
//! transition (`extensions.compatObjectFormat`) the repository's main format drives everything.

/// The hash a repository names its objects with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum ObjectFormat {
    #[default]
    Sha1,
    Sha256,
    /// A format this build does not know by name: `name` as git reports it, `hex_len` measured
    /// from an id git made. Everything length-agnostic works; the UI says it is untested.
    Other {
        name: String,
        hex_len: usize,
    },
}

/// Shortest and longest full id the parsers accept (any even length between).
pub const MIN_ID_LEN: usize = 40;
pub const MAX_ID_LEN: usize = 128;

/// Shortest abbreviation git accepts for an id (`core.abbrev` minimum).
pub const MIN_ABBREV: usize = 4;

/// git's own default abbreviation, used only when git could not be asked (an unborn HEAD).
pub const DEFAULT_ABBREV: usize = 7;

/// The first `len` digits of `id` (all of it when shorter). `len` comes from git
/// (`Repo::abbrev`).
pub fn short(id: &str, len: usize) -> &str {
    &id[..id.len().min(len.max(MIN_ABBREV))]
}

impl ObjectFormat {
    /// From `git rev-parse --show-object-format` output and, for a name this build does not
    /// know, the length of an id git made in the repository (`git hash-object --stdin` of empty
    /// input). git older than 2.29 echoes the unknown option back; every repository it can open
    /// is SHA-1, so that is SHA-1.
    pub fn from_git(name: &str, sample_id: Option<&str>) -> Self {
        match name.trim() {
            "sha256" => Self::Sha256,
            "sha1" | "" => Self::Sha1,
            n if n.starts_with('-') => Self::Sha1,
            n => Self::Other {
                name: n.to_string(),
                hex_len: sample_id
                    .map(str::trim)
                    .filter(|s| is_full_id(s))
                    .map_or(0, str::len),
            },
        }
    }

    /// Whether [`Self::from_git`] needs a sample id to learn the length.
    pub fn needs_sample(name: &str) -> bool {
        let n = name.trim();
        !matches!(n, "sha1" | "sha256" | "") && !n.starts_with('-')
    }

    /// Hex digits in a full id (0 if git gave no usable sample for an unknown format).
    pub fn hex_len(&self) -> usize {
        match self {
            Self::Sha1 => 40,
            Self::Sha256 => 64,
            Self::Other { hex_len, .. } => *hex_len,
        }
    }

    /// The all-zero id git uses for "no object", built from the length. No app code compares
    /// against it yet (parsers never need to); tests build fixtures with it.
    #[cfg(test)]
    pub fn null_id(&self) -> String {
        "0".repeat(self.hex_len())
    }

    /// git's own name for the format (`--object-format=<name>`).
    pub fn name(&self) -> &str {
        match self {
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Other { name, .. } => name,
        }
    }

    /// The only format hosts and josh are known to handle. Gates those features, nothing else.
    pub fn is_sha1(&self) -> bool {
        *self == Self::Sha1
    }

    /// A format this build has not been tested with.
    pub fn is_untested(&self) -> bool {
        matches!(self, Self::Other { .. })
    }
}

fn all_hex(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn full_len(n: usize) -> bool {
    (MIN_ID_LEN..=MAX_ID_LEN).contains(&n) && n.is_multiple_of(2)
}

/// A full object id of any format: an even number of hex digits from 40 to 128.
pub fn is_full_id(s: &str) -> bool {
    full_len(s.len()) && all_hex(s)
}

/// A null id of any format (all zeros, a full id's length).
#[cfg(test)]
pub fn is_null_id(s: &str) -> bool {
    full_len(s.len()) && s.bytes().all(|b| b == b'0')
}

/// Text that could start an id of any format (1 to 128 hex digits): what an id search takes.
pub fn is_id_prefix(s: &str) -> bool {
    (1..=MAX_ID_LEN).contains(&s.len()) && all_hex(s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;

    #[test]
    fn reads_the_format_and_defaults_to_sha1() {
        assert_eq!(
            ObjectFormat::from_git("sha256\n", None),
            ObjectFormat::Sha256
        );
        assert_eq!(ObjectFormat::from_git("sha1\n", None), ObjectFormat::Sha1);
        assert_eq!(
            ObjectFormat::from_git("--show-object-format", None),
            ObjectFormat::Sha1
        );
        assert_eq!(ObjectFormat::Sha256.null_id().len(), 64);
        assert_eq!(ObjectFormat::Sha1.null_id().len(), 40);
    }

    #[test]
    fn an_unknown_format_takes_its_length_from_git() {
        let f = ObjectFormat::from_git("sha384\n", Some(&format!("{}\n", "c".repeat(96))));
        assert_eq!(f.hex_len(), 96);
        assert_eq!(f.name(), "sha384");
        assert_eq!(f.null_id(), "0".repeat(96));
        assert!(f.is_untested() && !f.is_sha1());
        assert!(ObjectFormat::needs_sample("sha384"));
        assert!(!ObjectFormat::needs_sample("sha256"));
    }

    #[test]
    fn ids_of_any_even_length_are_accepted() {
        for n in [40, 64, 96, 128] {
            assert!(is_full_id(&"a".repeat(n)), "{n}");
            assert!(is_null_id(&"0".repeat(n)), "{n}");
        }
        assert!(!is_full_id(&"a".repeat(41)));
        assert!(!is_full_id(&"a".repeat(130)));
        assert!(!is_full_id(&"g".repeat(40)));
        assert!(!is_null_id(&"0".repeat(39)));
        assert!(is_id_prefix("abcd"));
        assert!(is_id_prefix(&"f".repeat(96)));
        assert!(!is_id_prefix(""));
        assert!(!is_id_prefix(&"f".repeat(129)));
        assert_eq!(short(&"ab".repeat(48), 9), "ababababa");
        assert_eq!(short("abc", 9), "abc");
    }

    /// Every parser, fed git's machine output with ids of SHA-1, SHA-256 and a synthetic
    /// 96-digit format (a future hash): nothing may depend on the length.
    #[test]
    fn parsers_take_ids_of_any_length() {
        use crate::git::{
            blame, conflict, file_history, log, reflog, refs, search, stash, status, submodule,
            worktree,
        };
        for n in [40, 64, 96] {
            let h = |c: char| c.to_string().repeat(n);
            let (a, b, z) = (h('a'), h('b'), "0".repeat(n));

            let l = log::parse(
                format!("\u{1e}{a}\u{1f}{b}\u{1f}Ann\u{1f}a@x\u{1f}1\u{1f}s").as_bytes(),
            )
            .unwrap();
            assert_eq!((l[0].id.len(), l[0].parents[0].len()), (n, n));

            let r = refs::parse(format!("refs/heads/main\0{a}\0\0*\0\0\n").as_bytes()).unwrap();
            assert_eq!(r[0].target, a);

            let st = status::parse(
                format!(
                    "# branch.oid {a}\0# branch.head main\0\
                     1 M. N... 100644 100644 100644 {a} {b} f.txt\0\
                     1 A. N... 000000 100644 100644 {z} {b} new.txt\0"
                )
                .as_bytes(),
            )
            .unwrap();
            assert_eq!(st.branch.oid.as_deref(), Some(a.as_str()));
            assert_eq!(st.files.len(), 2, "{n}");

            let bl = blame::parse(
                format!(
                    "{a} 1 1 1\nauthor Ann\nauthor-mail <a@x>\nauthor-time 1\nsummary s\n\
                     filename f\n\tline\n"
                )
                .as_bytes(),
            )
            .unwrap();
            assert_eq!(bl.commits[0].id, a);

            let fh = file_history::parse(
                format!("\u{1e}{a}\u{1f}{b}\u{1f}Ann\u{1f}a@x\u{1f}1\u{1f}s\0\nM\0f\0").as_bytes(),
                "f",
            )
            .unwrap();
            assert_eq!(fh[0].file.path, "f");

            let w = worktree::parse(
                format!("worktree /r\0HEAD {a}\0branch refs/heads/main\0\0").as_bytes(),
            )
            .unwrap();
            assert_eq!(w[0].head.as_deref(), Some(a.as_str()));

            let u =
                conflict::parse_unmerged(format!("100644 {a} 2\tf\0100644 {b} 3\tf\0").as_bytes())
                    .unwrap();
            assert_eq!(u[0].theirs.as_ref().unwrap().oid, b);

            let sm = submodule::parse_status(format!(" {a} sub (heads/main)\nU{z} c\n").as_bytes())
                .unwrap();
            assert_eq!(sm[0].commit, a);

            let sh =
                stash::parse(format!("{a}\x1f{b} {a}\x1fstash@{{0}}\x1f1\x1fWIP\n").as_bytes())
                    .unwrap();
            assert_eq!(sh[0].base, b);

            let rl = reflog::parse(format!("{a}\x1fcommit: s\n").as_bytes()).unwrap();
            assert_eq!(rl[0].id, a);

            let ids = search::parse_ids(format!("{a}\n{b}\n").as_bytes(), Some("bb")).unwrap();
            assert_eq!(ids, std::slice::from_ref(&b));

            let links = crate::app::links::find(&format!("fixed in {}", "1f".repeat(n / 2)));
            assert_eq!(links.len(), 1, "a {n}-digit id in a message is a link");
        }
    }

    /// A real SHA-256 repository end to end: the format and abbreviation are read from git, and
    /// commits, branches, status, the graph, diffs, stashes, blame and the reflog all work.
    #[test]
    fn a_sha256_repository_works_end_to_end() {
        use crate::git::repo::testutil::{git, init_sha256, sha256_supported, user_repo};
        if !sha256_supported() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("r");
        std::fs::create_dir(&dir).unwrap();
        init_sha256(&dir);
        let repo = user_repo(&dir);
        assert_eq!(repo.format, ObjectFormat::Sha256);
        std::fs::write(dir.join("a.txt"), "one\n").unwrap();
        git(&dir, &["add", "a.txt"]);
        git(&dir, &["commit", "-q", "-m", "first"]);
        git(&dir, &["switch", "-q", "-c", "side"]);
        std::fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
        git(&dir, &["commit", "-q", "-am", "second"]);

        let repo = user_repo(&dir);
        let head = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(head.len(), 64);
        assert_eq!(
            repo.abbrev,
            git(&dir, &["rev-parse", "--short", "HEAD"]).trim().len()
        );
        let page = repo.log_page(0, 10).unwrap();
        assert_eq!(page.len(), 2);
        assert_eq!(page[0].id, head);
        assert!(
            repo.refs()
                .wait()
                .unwrap()
                .iter()
                .any(|r| r.name == "side" && r.target == head)
        );

        std::fs::write(dir.join("a.txt"), "changed\n").unwrap();
        let st = repo.status().wait().unwrap();
        assert_eq!(st.branch.oid.as_deref(), Some(head.as_str()));
        assert_eq!(st.files.len(), 1);
        git(&dir, &["stash", "-q"]);
        let stashes = repo.stashes().wait().unwrap();
        assert_eq!(stashes[0].id.len(), 64);
        git(&dir, &["stash", "pop", "-q"]);

        let bl = repo.blame(Some("HEAD"), "a.txt", false).wait().unwrap();
        assert!(bl.commits.iter().all(|c| c.id.len() == 64));
        let reflog = repo.reflog().wait().unwrap();
        assert_eq!(reflog[0].id, head);
    }
}
