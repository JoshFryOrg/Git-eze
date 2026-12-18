//! Commit signing (N3d): `signing status|keys|setup|check`, the same `git::signing` calls the
//! app makes. Setting it up changes git's config: it needs `--yes`.

use serde_json::{Value, json};

use crate::cli::args::SigningCmd;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::signing::{self, Scope, Sig, SigningKey};

fn key_json(k: &SigningKey) -> Value {
    match k {
        SigningKey::Ssh {
            path,
            kind,
            comment,
        } => json!({"kind": "ssh", "path": path, "type": kind, "comment": comment}),
        SigningKey::Gpg { id, uid } => json!({"kind": "gpg", "id": id, "uid": uid}),
    }
}

fn sig_word(s: Sig) -> &'static str {
    match s {
        Sig::None => "none",
        Sig::Verified => "verified",
        Sig::Unverified => "unverified",
        Sig::Bad => "bad",
    }
}

async fn keys_here(cx: &Context, dir: &std::path::Path) -> Vec<SigningKey> {
    let mut keys = directories::UserDirs::new()
        .map(|d| signing::ssh_keys(&d.home_dir().join(".ssh")))
        .unwrap_or_default();
    keys.extend(signing::gpg_keys(std::path::Path::new("gpg"), dir, &cx.log).await);
    keys
}

pub async fn run(cmd: &SigningCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    match cmd {
        SigningCmd::Status => {
            let c = repo.signing_config().await;
            Ok(Outcome::new(
                json!({"sign_commits": c.sign_commits, "format": c.format, "key": c.key}),
                if c.sign_commits {
                    format!("commits are signed ({})", c.format)
                } else {
                    "commits are not signed".into()
                },
            ))
        }
        SigningCmd::Keys => {
            let keys = keys_here(cx, &repo.root).await;
            Ok(Outcome::new(
                json!({"keys": keys.iter().map(key_json).collect::<Vec<_>>()}),
                keys.iter()
                    .map(|k| k.label())
                    .collect::<Vec<_>>()
                    .join("\n"),
            ))
        }
        SigningCmd::Setup { ssh, gpg, global } => {
            let key = match (ssh, gpg) {
                (Some(p), _) => {
                    let text = std::fs::read_to_string(p).map_err(|e| {
                        CliError::new(
                            exit::NOT_FOUND,
                            "not_found",
                            format!("{}: {e}", p.display()),
                        )
                    })?;
                    let (kind, comment) = text
                        .lines()
                        .next()
                        .and_then(signing::parse_ssh_pub)
                        .ok_or_else(|| {
                            CliError::new(
                                exit::USAGE,
                                "usage",
                                format!("{} is not an SSH public key", p.display()),
                            )
                            .hint("pass the .pub file")
                        })?;
                    SigningKey::Ssh {
                        path: p.clone(),
                        kind,
                        comment,
                    }
                }
                (None, Some(id)) => SigningKey::Gpg {
                    id: id.clone(),
                    uid: String::new(),
                },
                (None, None) => {
                    return Err(CliError::new(exit::USAGE, "usage", "which key?")
                        .hint("pass --ssh FILE.pub or --gpg KEYID (see `signing keys`)"));
                }
            };
            let scope = if *global { Scope::User } else { Scope::Repo };
            let commands: Vec<String> = signing::setup_commands(&key, scope)
                .iter()
                .map(|c| format!("git {}", c.join(" ")))
                .collect();
            let data = json!({"key": key_json(&key), "global": global, "commands": commands,
                "dry_run": cx.dry_run});
            cx.confirm(
                format!("this signs every new commit with {}", key.label()),
                data.clone(),
            )?;
            repo.set_up_signing(&key, scope)
                .await
                .map_err(CliError::git)?;
            Ok(Outcome::new(data, "new commits are signed"))
        }
        SigningCmd::Check { rev } => {
            let id = repo
                .git
                .run_async(
                    ["rev-parse", "--verify", &format!("{rev}^{{commit}}")],
                    crate::git::Mode::Background,
                )
                .await
                .map_err(|_| {
                    CliError::new(
                        exit::NOT_FOUND,
                        "not_found",
                        format!("{rev} is not a commit"),
                    )
                })?;
            let id = String::from_utf8_lossy(&id).trim().to_string();
            let sigs = repo
                .signatures(std::slice::from_ref(&id))
                .await
                .map_err(CliError::git)?;
            let (sig, signer) = sigs.get(&id).cloned().unwrap_or_default();
            Ok(Outcome::new(
                json!({"id": id, "signature": sig_word(sig), "signer": signer}),
                format!("{} {}", sig_word(sig), signer),
            ))
        }
    }
}
