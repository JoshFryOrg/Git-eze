//! Files worth a second look before they are committed (maintainer, 2026-12-31, who chose each
//! kind): secrets, database copies, what a tool downloads or leaves behind, and files too large
//! for a server to take. Only a warning: the user may always commit them.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::Path;

use super::repo::Repo;
use super::status::{Change, FileEntry, FileState};
use super::{GitError, Mode};

/// The most a file may hold before GitHub refuses the push.
const TOO_LARGE: u64 = 100 * 1024 * 1024;
/// How much of a file is read to tell what it is.
const HEAD: u64 = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Risk {
    /// `.env` and its kind: settings with passwords.
    Settings,
    PrivateKey,
    KeyStore,
    /// A tool's saved sign-in (`.netrc`, `.npmrc` with a token).
    Login,
    CloudKey,
    /// Terraform's record of what it made, passwords included.
    TerraformState,
    /// A key or token in a line being added.
    Token,
    Database,
    /// `node_modules`.
    Dependencies,
    /// `.DS_Store` and the like.
    Clutter,
    TooLarge,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Found {
    pub risk: Risk,
    /// The file, or the folder (ending in `/`) for a whole one.
    pub path: String,
    /// Git does not have it yet, so ignoring it keeps it out.
    pub new: bool,
}

impl Found {
    /// Its line for `.gitignore`: the file itself, a clutter file wherever it is, or the folder.
    /// `None` when ignoring is no answer: git has the file already, or it is code with a token.
    pub fn ignore(&self) -> Option<String> {
        if !self.new || self.risk == Risk::Token {
            return None;
        }
        let name = self.path.trim_end_matches('/').rsplit('/').next()?;
        Some(match self.risk {
            Risk::Clutter => name.to_string(),
            Risk::Dependencies => format!("{name}/"),
            _ => super::ops::ignore_choices(&self.path).into_iter().next()?.1,
        })
    }
}

/// What a file's name alone says; `Err` names a kind only its contents can settle.
fn by_name(path: &str) -> Option<Result<Risk, Risk>> {
    let path = path.to_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    let ends = |all: &[&str]| all.iter().any(|e| name.ends_with(e));
    let is = |all: &[&str]| all.contains(&name);
    if name == ".env" || name.starts_with(".env.") {
        let shared = ["example", "sample", "template", "dist", "defaults"];
        return (!shared.iter().any(|s| name.contains(s))).then_some(Ok(Risk::Settings));
    }
    Some(if is(&[".ds_store", "thumbs.db", "desktop.ini"]) {
        Ok(Risk::Clutter)
    } else if is(&["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519"]) || ends(&[".pem", ".key", ".ppk"])
    {
        Err(Risk::PrivateKey)
    } else if ends(&[".pfx", ".p12", ".jks", ".keystore", ".kdbx"]) {
        Ok(Risk::KeyStore)
    } else if is(&[".pypirc", ".netrc", "_netrc", ".git-credentials"]) {
        Ok(Risk::Login)
    } else if name == ".npmrc" {
        Err(Risk::Login)
    } else if name == "credentials.json"
        || (name.ends_with(".json")
            && (name.starts_with("service-account") || name.starts_with("service_account")))
        || path.ends_with(".aws/credentials")
    {
        Ok(Risk::CloudKey)
    } else if ends(&[".tfstate", ".tfstate.backup"]) {
        Ok(Risk::TerraformState)
    } else if ends(&[
        ".sqlite", ".sqlite3", ".db", ".db3", ".bak", ".dump", ".mdf", ".dmp",
    ]) {
        Ok(Risk::Database)
    } else if name.ends_with(".sql") {
        Err(Risk::Database)
    } else {
        return None;
    })
}

/// Whether the start of a file bears out what its name suggests.
fn borne_out(risk: Risk, text: &str) -> bool {
    match risk {
        Risk::PrivateKey => {
            text.contains("PRIVATE KEY-----") || text.contains("PuTTY-User-Key-File")
        }
        // A token written out, not one read from the environment (`${NPM_TOKEN}`).
        Risk::Login => text.lines().any(|l| {
            let key = ["_authToken=", "_auth=", "_password="];
            let value = key.iter().find_map(|k| Some(l.split_once(k)?.1.trim()));
            value.is_some_and(|v| !v.is_empty() && !v.starts_with("${"))
        }),
        // The first lines the dump tools write; a migration or a schema has none.
        Risk::Database => [
            "PostgreSQL database dump",
            "-- MySQL dump",
            "-- MariaDB dump",
            "PRAGMA foreign_keys=OFF;",
        ]
        .iter()
        .any(|s| text.contains(s)),
        _ => true,
    }
}

/// The folder of `path` that a package manager filled, if it is in one.
fn dependencies(path: &str) -> Option<&str> {
    let at = match path.starts_with("node_modules/") {
        true => 0,
        false => path.find("/node_modules/")? + 1,
    };
    Some(&path[..at + "node_modules/".len()])
}

/// The files of `files` that a commit takes: the staged ones, or every change.
fn taken(files: &[FileEntry], all: bool) -> impl Iterator<Item = &FileEntry> {
    files.iter().filter(move |f| {
        let deleted = matches!(
            f.state,
            FileState::Tracked { index, worktree }
                if index == Change::Deleted || (all && worktree == Change::Deleted)
        );
        !deleted && (f.is_staged() || (all && f.is_unstaged()))
    })
}

fn is_new(f: &FileEntry) -> bool {
    matches!(
        f.state,
        FileState::Untracked
            | FileState::Tracked {
                index: Change::Added,
                ..
            }
    )
}

/// Looks at the files themselves (their names, the start of some, their size). Reads the disk, so
/// it runs off the UI thread. With `all`, new files git has not seen are searched for tokens too:
/// no diff shows them.
pub fn look(root: &Path, files: &[FileEntry], all: bool) -> Vec<Found> {
    let mut found = BTreeSet::new();
    for f in taken(files, all) {
        let new = is_new(f);
        if let Some(folder) = dependencies(&f.path) {
            if new {
                found.insert(Found {
                    risk: Risk::Dependencies,
                    path: folder.to_string(),
                    new,
                });
            }
            continue;
        }
        let at = root.join(&f.path);
        let mut add = |risk| {
            found.insert(Found {
                risk,
                path: f.path.clone(),
                new,
            })
        };
        let start = || {
            let mut start = Vec::new();
            let file = std::fs::File::open(&at).ok()?;
            file.take(HEAD).read_to_end(&mut start).ok()?;
            Some(String::from_utf8_lossy(&start).into_owned())
        };
        // One git has already was let in before: its name says nothing new.
        let named = by_name(&f.path).filter(|_| new);
        match named {
            Some(Ok(risk)) => {
                add(risk);
                continue;
            }
            Some(Err(risk)) if start().is_some_and(|t| borne_out(risk, &t)) => {
                add(risk);
                continue;
            }
            _ => {}
        }
        if std::fs::metadata(&at).is_ok_and(|m| m.len() > TOO_LARGE) {
            add(Risk::TooLarge);
        } else if f.state == FileState::Untracked
            && start().is_some_and(|t| crate::ai::secrets::scan(&t).is_some())
        {
            add(Risk::Token);
        }
    }
    found.into_iter().collect()
}

/// The files whose added lines in `diff` hold a token.
fn tokens(diff: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut file = "";
    // A line of the file that starts with "++ " is told from a header by being inside a hunk.
    let mut left = 0usize;
    for line in diff.lines() {
        if left == 0 {
            if let Some(path) = line.strip_prefix("+++ b/") {
                file = path.trim_end_matches('\t');
            } else if let Some(h) = line.strip_prefix("@@ ") {
                let plus = h.split(' ').find_map(|p| p.strip_prefix('+'));
                let count = plus.and_then(|p| p.split_once(',')).map(|(_, n)| n);
                left = count.map_or(1, |n| n.parse().unwrap_or(0));
            }
        } else if let Some(added) = line.strip_prefix('+') {
            left -= 1;
            if crate::ai::secrets::scan(added).is_some() {
                out.insert(file.to_string());
            }
        }
    }
    out
}

impl Repo {
    /// The files whose lines being added hold a key or a token.
    pub async fn added_tokens(&self, all: bool) -> Result<Vec<Found>, GitError> {
        let mut args = vec![
            "-c",
            "core.quotePath=false",
            "diff",
            "-U0",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
        ];
        args.push(if all { "HEAD" } else { "--cached" });
        let out = self.git.run_async(args, Mode::Background).await?;
        Ok(tokens(&String::from_utf8_lossy(&out))
            .into_iter()
            .map(|path| Found {
                risk: Risk::Token,
                path,
                new: false,
            })
            .collect())
    }

    /// Of `found`, the large files Git LFS does not keep.
    pub async fn without_lfs(&self, found: Vec<Found>) -> Vec<Found> {
        let mut out = Vec::new();
        for f in found {
            let kept = f.risk == Risk::TooLarge && {
                let args = ["check-attr", "-z", "filter", "--", &f.path];
                let read = self.git.run_async(args, Mode::Background).await;
                read.is_ok_and(|o| o.split(|b| *b == 0).any(|v| v == b"lfs"))
            };
            if !kept {
                out.push(f);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;
    use crate::git::repo::testutil::{git, init, user_repo};

    // Made up, and in pieces so that no scanner takes this file for a leak.
    const TOKEN: &str = concat!("ghp", "_abcdefghijklmnopqrstuvwxyz0123456789");

    #[test]
    fn each_kind_is_found_and_its_innocent_twin_is_not() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let key = concat!("-----BEGIN PRIVATE", " KEY-----\nx\n");
        let files = [
            ("app/.env", "A=1", Some(Risk::Settings)),
            (".env.example", "A=1", None),
            ("server.pem", key, Some(Risk::PrivateKey)),
            ("public.pem", "-----BEGIN CERTIFICATE-----\n", None),
            ("id_ed25519", key, Some(Risk::PrivateKey)),
            ("store.pfx", "x", Some(Risk::KeyStore)),
            (".npmrc", "//r/:_authToken=abc", Some(Risk::Login)),
            ("web/.npmrc", "//r/:_authToken=${T}\nsave=true", None),
            ("service-account-1.json", "{}", Some(Risk::CloudKey)),
            ("infra/x.tfstate", "{}", Some(Risk::TerraformState)),
            ("notes.txt", TOKEN, Some(Risk::Token)),
            ("data.sqlite", "x", Some(Risk::Database)),
            ("all.sql", "-- MySQL dump 10.13", Some(Risk::Database)),
            ("migrations/1.sql", "CREATE TABLE a (b int);", None),
            ("img/Thumbs.db", "x", Some(Risk::Clutter)),
            ("src/main.rs", "fn main() {}", None),
        ];
        for (path, text, _) in files {
            let at = tmp.path().join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        for p in ["a.js", "b/c.js"] {
            let at = tmp.path().join("web/node_modules").join(p);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, "x").unwrap();
        }
        let repo = user_repo(tmp.path());
        let status = repo.status().wait().unwrap();
        let found = look(tmp.path(), &status.files, true);
        for (path, _, risk) in files {
            let got = found.iter().find(|f| f.path == path).map(|f| f.risk);
            assert_eq!(got, risk, "{path}");
        }
        let folder: Vec<_> = found
            .iter()
            .filter(|f| f.risk == Risk::Dependencies)
            .collect();
        assert_eq!(folder.len(), 1, "one line for the whole folder");
        assert_eq!(folder[0].path, "web/node_modules/");
        assert_eq!(folder[0].ignore().as_deref(), Some("node_modules/"));
        let ignore = |p: &str| found.iter().find(|f| f.path == p).unwrap().ignore();
        assert_eq!(ignore("app/.env").as_deref(), Some("/app/.env"));
        assert_eq!(ignore("img/Thumbs.db").as_deref(), Some("Thumbs.db"));
        assert_eq!(
            ignore("notes.txt"),
            None,
            "a token is taken out, not ignored"
        );
        assert!(
            look(tmp.path(), &status.files, false).is_empty(),
            "none staged"
        );
    }

    #[test]
    fn only_lines_being_added_are_searched_and_known_files_pass() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        let at = |p: &str| tmp.path().join(p);
        std::fs::write(at("a b.txt"), format!("{TOKEN}\n")).unwrap();
        std::fs::write(at(".env"), "A=1\n").unwrap();
        git(tmp.path(), &["add", "."]);
        git(tmp.path(), &["commit", "-q", "-m", "one"]);
        let repo = user_repo(tmp.path());
        std::fs::write(at("a b.txt"), format!("{TOKEN}\nmore\n")).unwrap();
        std::fs::write(at(".env"), "A=2\n").unwrap();
        assert!(repo.added_tokens(true).wait().unwrap().is_empty());
        std::fs::write(at("a b.txt"), format!("{TOKEN}\nx = \"{TOKEN}\"\n")).unwrap();
        assert!(
            repo.added_tokens(false).wait().unwrap().is_empty(),
            "not staged"
        );
        let found = repo.added_tokens(true).wait().unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].path, "a b.txt");
        let status = repo.status().wait().unwrap();
        assert!(look(tmp.path(), &status.files, true).is_empty());
    }

    #[test]
    fn a_very_large_file_is_found_unless_lfs_keeps_it() {
        let tmp = tempfile::tempdir().unwrap();
        init(tmp.path());
        for name in ["film.mov", "kept.bin"] {
            let f = std::fs::File::create(tmp.path().join(name)).unwrap();
            f.set_len(TOO_LARGE + 1).unwrap();
        }
        std::fs::write(tmp.path().join(".gitattributes"), "*.bin filter=lfs\n").unwrap();
        let repo = user_repo(tmp.path());
        let status = repo.status().wait().unwrap();
        let found = look(tmp.path(), &status.files, true);
        assert_eq!(found.len(), 2);
        let found = repo.without_lfs(found).wait();
        assert_eq!(found.len(), 1);
        assert_eq!(
            (found[0].path.as_str(), found[0].risk),
            ("film.mov", Risk::TooLarge)
        );
    }
}
