//! The login git itself uses for an HTTPS remote: `account git-status`, `git-save`, `git-forget`,
//! the same `git::saved_login` calls the sign-in dialog makes. The secret comes on standard
//! input, goes to git, and is in no output, argument or log.

use std::io::Read;

use serde_json::json;

use crate::cli::args::AccountCmd;
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::git::saved_login::{self, Keeper, LoginError};
use crate::secret::Secret;

/// Longer than any token; a larger input is a file sent by mistake.
const MAX_SECRET: u64 = 16 * 1024;

fn keeper_word(k: Keeper) -> &'static str {
    match k {
        Keeper::Nobody => "nobody",
        Keeper::PlainFile => "plain-file",
        Keeper::Memory => "memory",
        Keeper::Helper => "helper",
    }
}

fn refused(e: LoginError, tokens_only: bool) -> CliError {
    let hint = "set `credential.helper` in git first, for example to `manager` or `osxkeychain`";
    match e {
        LoginError::Git(e) => CliError::git(e),
        e @ LoginError::Nobody => {
            CliError::new(exit::PRECONDITION, "no_credential_helper", e.to_string()).hint(hint)
        }
        e @ LoginError::NotKept => CliError::new(exit::REFUSED, "not_kept", e.to_string()),
        e @ LoginError::Refused => {
            let err = CliError::new(exit::REFUSED, "sign_in_refused", e.to_string());
            if tokens_only {
                err.hint("this host takes a token, not an account password")
            } else {
                err
            }
        }
        e => CliError::usage("bad_login", e.to_string()),
    }
}

pub(super) fn read_secret() -> Result<Secret, CliError> {
    let mut text = String::new();
    std::io::stdin()
        .take(MAX_SECRET)
        .read_to_string(&mut text)
        .map_err(|_| CliError::usage("bad_login", "standard input could not be read as text"))?;
    // `echo` and a here-string end the line; the rest is as typed.
    let end = text.trim_end_matches(['\r', '\n']).len();
    text.truncate(end);
    Ok(Secret::typed(text))
}

pub async fn run(cmd: &AccountCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (_, repo) = cx.open().await?;
    let Some(target) = repo.login_target().await else {
        return Err(CliError::new(
            exit::PRECONDITION,
            "not_https",
            "the repository's remote is not an https address",
        ));
    };
    let host = target.host.clone();
    match cmd {
        AccountCmd::GitSave { name } => {
            let secret = read_secret()?;
            repo.save_login(&target, name, secret)
                .await
                .map_err(|e| refused(e, target.tokens_only()))?;
            Ok(Outcome::new(
                json!({"host": host, "name": name, "dry_run": cx.dry_run}),
                format!("git keeps the login of {name} for {host}"),
            ))
        }
        AccountCmd::GitForget { name } => {
            let known = match name {
                Some(n) => Some(n.clone()),
                None => repo.login_name(&target).await,
            };
            let name = known
                .ok_or_else(|| CliError::usage("no_name", "say which name's login to forget"))?;
            cx.confirm(
                format!("git forgets the login of {name} for {host}"),
                json!({"host": host, "name": name}),
            )?;
            saved_login::forget(&repo.git, &target, &name)
                .await
                .map_err(CliError::git)?;
            Ok(Outcome::new(
                json!({"host": host, "name": name, "dry_run": cx.dry_run}),
                format!("git forgot the login of {name} for {host}"),
            ))
        }
        _ => {
            let name = repo.login_name(&target).await;
            let keeper = keeper_word(saved_login::keeper(&repo.git, &target).await);
            let human = format!(
                "{host}: {}, kept by: {keeper}",
                name.as_deref().unwrap_or("-")
            );
            Ok(Outcome::new(
                json!({"host": host, "name": name, "keeper": keeper,
                    "tokens_only": target.tokens_only()}),
                human,
            ))
        }
    }
}
