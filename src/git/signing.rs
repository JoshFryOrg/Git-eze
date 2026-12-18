//! Commit signing (N3d): the SSH and GPG keys on this computer that can sign, the `git config`
//! commands that turn signing on (run through the user's git after a confirmation), and each
//! commit's signature as git reports it (`%G?`). Reading a public key file or gpg's key list
//! reads no secret: private keys are never opened.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::repo::Repo;
use super::{CommandLog, GitError, Mode, Runner};

/// A key that can sign commits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SigningKey {
    /// An SSH public key file (`~/.ssh/*.pub`); git signs with its private half through ssh-keygen.
    Ssh {
        path: PathBuf,
        kind: String,
        comment: String,
    },
    /// A GPG secret key that can sign: its long id and first user id.
    Gpg { id: String, uid: String },
}

impl SigningKey {
    /// A short name for a list ("ssh-ed25519 ann@laptop", "GPG Ann <ann@x>").
    pub fn label(&self) -> String {
        match self {
            SigningKey::Ssh {
                kind,
                comment,
                path,
            } => {
                let name = path.file_name().map(|f| f.to_string_lossy().into_owned());
                format!(
                    "SSH {kind} {}",
                    if comment.is_empty() {
                        name.unwrap_or_default()
                    } else {
                        comment.clone()
                    }
                )
            }
            SigningKey::Gpg { id, uid } => format!("GPG {uid} ({id})"),
        }
    }
}

/// Where the signing settings are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// This repository's own config (`--local`).
    Repo,
    /// Every repository of this user (`--global`).
    User,
}

/// The `git config` argument vectors that sign every commit with `key`.
pub fn setup_commands(key: &SigningKey, scope: Scope) -> Vec<Vec<String>> {
    let flag = match scope {
        Scope::Repo => "--local",
        Scope::User => "--global",
    };
    let set = |k: &str, v: &str| vec!["config".into(), flag.into(), k.into(), v.into()];
    let (format, value) = match key {
        SigningKey::Ssh { path, .. } => ("ssh", path.to_string_lossy().into_owned()),
        SigningKey::Gpg { id, .. } => ("openpgp", id.clone()),
    };
    vec![
        set("gpg.format", format),
        set("user.signingkey", &value),
        set("commit.gpgsign", "true"),
    ]
}

/// Parses one public key line (`ssh-ed25519 AAAA... comment`); `None` for anything else.
pub fn parse_ssh_pub(line: &str) -> Option<(String, String)> {
    let mut parts = line.split_whitespace();
    let kind = parts.next()?;
    let known = kind.starts_with("ssh-") || kind.starts_with("ecdsa-") || kind.starts_with("sk-");
    let blob = parts.next()?;
    if !known || blob.len() < 16 {
        return None;
    }
    Some((kind.to_string(), parts.collect::<Vec<_>>().join(" ")))
}

/// The SSH public keys in `ssh_dir` (normally `~/.ssh`), by file name.
pub fn ssh_keys(ssh_dir: &Path) -> Vec<SigningKey> {
    let Ok(entries) = std::fs::read_dir(ssh_dir) else {
        return Vec::new();
    };
    let mut out: Vec<SigningKey> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "pub"))
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            let (kind, comment) = parse_ssh_pub(text.lines().next()?)?;
            Some(SigningKey::Ssh {
                path: p,
                kind,
                comment,
            })
        })
        .collect();
    out.sort_by_key(|k| k.label());
    out
}

/// The signing keys from `gpg --list-secret-keys --with-colons`: each `sec` record whose
/// capabilities (field 12) allow signing, with the first `uid` after it. Revoked or expired
/// keys (validity `r` or `e`) are left out.
pub fn parse_gpg_colons(text: &str) -> Vec<SigningKey> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let f: Vec<&str> = line.split(':').collect();
        match f.first().copied() {
            Some("sec") => {
                let validity = f.get(1).copied().unwrap_or("");
                let caps = f.get(11).copied().unwrap_or("");
                current = (!matches!(validity, "r" | "e")
                    && caps.to_ascii_lowercase().contains('s'))
                .then(|| f.get(4).copied().unwrap_or("").to_string())
                .filter(|id| !id.is_empty());
            }
            Some("uid") => {
                if let Some(id) = current.take() {
                    out.push(SigningKey::Gpg {
                        id,
                        uid: f.get(9).copied().unwrap_or("").to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

/// The GPG keys that can sign, through the user's `gpg` (logged); none when gpg is missing.
pub async fn gpg_keys(gpg: &Path, dir: &Path, log: &CommandLog) -> Vec<SigningKey> {
    let r = Runner::new(gpg, dir, log.clone());
    r.run_async(
        ["--batch", "--list-secret-keys", "--with-colons"],
        Mode::Background,
    )
    .await
    .map(|out| parse_gpg_colons(&String::from_utf8_lossy(&out)))
    .unwrap_or_default()
}

/// A commit's signature, from git's `%G?` letter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sig {
    /// Not signed.
    #[default]
    None,
    /// A good signature from a trusted key (`G`).
    Verified,
    /// Signed, but git cannot vouch for it: unknown trust, expired, or the key is not here
    /// (`U`, `X`, `Y`, `E`).
    Unverified,
    /// A bad signature or a revoked key (`B`, `R`).
    Bad,
}

pub fn sig_of(letter: &str) -> Sig {
    match letter {
        "G" => Sig::Verified,
        "U" | "X" | "Y" | "E" => Sig::Unverified,
        "B" | "R" => Sig::Bad,
        _ => Sig::None,
    }
}

/// Parses `%H%x1f%G?%x1f%GS` records, one per line.
pub fn parse_sigs(text: &str) -> HashMap<String, (Sig, String)> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\x1f');
            let id = f.next()?.trim();
            let sig = sig_of(f.next()?.trim());
            let signer = f.next().unwrap_or("").trim().to_string();
            (!id.is_empty()).then(|| (id.to_string(), (sig, signer)))
        })
        .collect()
}

/// Whether commits are signed here, and with what.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SigningConfig {
    pub sign_commits: bool,
    /// `openpgp` (git's default), `ssh` or `x509`.
    pub format: String,
    pub key: Option<String>,
}

impl Repo {
    async fn config_get(&self, key: &str) -> Option<String> {
        let out = self
            .git
            .run_accepting_with_input_async(
                ["config", "--get", key],
                Mode::Background,
                None,
                &[0, 1],
            )
            .await
            .ok()?;
        let v = String::from_utf8_lossy(&out).trim().to_string();
        (!v.is_empty()).then_some(v)
    }

    pub async fn signing_config(&self) -> SigningConfig {
        SigningConfig {
            sign_commits: self.config_get("commit.gpgsign").await.as_deref() == Some("true"),
            format: self
                .config_get("gpg.format")
                .await
                .unwrap_or_else(|| "openpgp".into()),
            key: self.config_get("user.signingkey").await,
        }
    }

    /// Turns signing on with `key`, one `git config` at a time (a user action each).
    pub async fn set_up_signing(&self, key: &SigningKey, scope: Scope) -> Result<(), GitError> {
        for args in setup_commands(key, scope) {
            self.git.run_async(args, Mode::User).await?;
        }
        Ok(())
    }

    /// The signatures of `ids`, as git verifies them (`git log --no-walk --stdin`).
    pub async fn signatures(
        &self,
        ids: &[String],
    ) -> Result<HashMap<String, (Sig, String)>, GitError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let input = ids.join("\n") + "\n";
        let out = self
            .git
            .run_accepting_with_input_async(
                [
                    "log",
                    "--no-walk=unsorted",
                    "--stdin",
                    "--format=%H%x1f%G?%x1f%GS",
                ],
                Mode::Background,
                Some(input.as_bytes()),
                &[0],
            )
            .await?;
        Ok(parse_sigs(&String::from_utf8_lossy(&out)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait;
    use crate::git::repo::testutil::{git, init, user_repo};

    #[test]
    fn public_ssh_keys_are_found_and_anything_else_skipped() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        std::fs::write(
            d.join("id_ed25519.pub"),
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIExample ann@laptop\n",
        )
        .unwrap();
        std::fs::write(d.join("id_ed25519"), "PRIVATE, never read").unwrap();
        std::fs::write(d.join("known_hosts.pub"), "not a key").unwrap();
        let keys = ssh_keys(d);
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].label(), "SSH ssh-ed25519 ann@laptop");
        assert!(ssh_keys(&d.join("missing")).is_empty());
    }

    #[test]
    fn gpg_signing_keys_come_from_the_colon_listing() {
        let text = "sec:u:255:22:AAAA1111BBBB2222:1700000000:::u:::scESC:::+:::23::0:\n\
                    fpr:::::::::0123:\n\
                    uid:u::::1700000000::HASH::Ann <ann@example.com>::::::::::0:\n\
                    sec:r:255:22:DEAD0000DEAD0000:1600000000:::u:::scESC:::+:::23::0:\n\
                    uid:r::::::HASH::Old <old@example.com>::::::::::0:\n\
                    sec:u:255:22:CCCC3333DDDD4444:1700000000:::u:::eE:::+:::23::0:\n\
                    uid:u::::::HASH::Enc only::::::::::0:\n";
        assert_eq!(
            parse_gpg_colons(text),
            vec![SigningKey::Gpg {
                id: "AAAA1111BBBB2222".into(),
                uid: "Ann <ann@example.com>".into()
            }]
        );
    }

    #[test]
    fn setup_commands_name_the_format_key_and_scope() {
        let ssh = SigningKey::Ssh {
            path: PathBuf::from("/h/.ssh/id.pub"),
            kind: "ssh-ed25519".into(),
            comment: String::new(),
        };
        let c = setup_commands(&ssh, Scope::Repo);
        assert_eq!(c[0], vec!["config", "--local", "gpg.format", "ssh"]);
        assert_eq!(c[1][3], PathBuf::from("/h/.ssh/id.pub").to_string_lossy());
        assert_eq!(c[2], vec!["config", "--local", "commit.gpgsign", "true"]);
        let gpg = SigningKey::Gpg {
            id: "AB".into(),
            uid: String::new(),
        };
        let c = setup_commands(&gpg, Scope::User);
        assert_eq!(c[0], vec!["config", "--global", "gpg.format", "openpgp"]);
    }

    #[test]
    fn signature_letters_and_records_are_read() {
        assert_eq!(sig_of("G"), Sig::Verified);
        assert_eq!(sig_of("E"), Sig::Unverified);
        assert_eq!(sig_of("B"), Sig::Bad);
        assert_eq!(sig_of("N"), Sig::None);
        let m = parse_sigs("a\x1fG\x1fAnn\nb\x1fN\x1f\n");
        assert_eq!(m["a"], (Sig::Verified, "Ann".into()));
        assert_eq!(m["b"].0, Sig::None);
    }

    #[test]
    fn unsigned_commits_read_as_not_signed_and_setup_writes_local_config() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("r");
        std::fs::create_dir(&dir).unwrap();
        init(&dir);
        std::fs::write(dir.join("f"), "x").unwrap();
        git(&dir, &["add", "f"]);
        git(
            &dir,
            &[
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@x",
                "commit",
                "-qm",
                "one",
            ],
        );
        let id = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        let repo = user_repo(&dir);
        let sigs = repo.signatures(std::slice::from_ref(&id)).wait().unwrap();
        assert_eq!(sigs[&id].0, Sig::None);
        assert!(!repo.signing_config().wait().sign_commits);
        let key = SigningKey::Ssh {
            path: tmp.path().join("k.pub"),
            kind: "ssh-ed25519".into(),
            comment: String::new(),
        };
        repo.set_up_signing(&key, Scope::Repo).wait().unwrap();
        let c = repo.signing_config().wait();
        assert!(c.sign_commits);
        assert_eq!(c.format, "ssh");
    }
}
