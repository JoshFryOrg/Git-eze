//! `ai key-set` and `ai key-remove`: the key of the hosted AI service, as Settings does it. The
//! key comes on standard input, goes to the service's check and the system's password store,
//! and is in no output, argument, log or file.

use serde_json::{Value, json};

use super::ai::ai_error;
use super::git_login::read_secret;
use crate::ai::Profile;
use crate::ai::hosted::{Hosted, Service, anthropic, key};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome};
use crate::secret::Secret;

fn no_store() -> CliError {
    CliError::new(
        exit::PRECONDITION,
        "no_key_store",
        "this computer has no password store to keep the key in",
    )
    .hint("add the key in the app's Settings: it keeps it until it closes")
}

pub async fn set(model: Option<&str>, cx: &Context) -> Result<Outcome, CliError> {
    let service: &'static Service = &anthropic::SERVICE;
    if let Some(m) = model
        && !service.models.iter().any(|known| known.id == m)
    {
        let known: Vec<&str> = service.models.iter().map(|m| m.id).collect();
        return Err(
            CliError::usage("unknown_model", format!("no model is called {m:?}"))
                .hint(format!("known models: {}", known.join(", "))),
        );
    }
    // Asked first: without one this command could only throw the key away.
    if !key::store_found().await {
        return Err(no_store());
    }
    let secret = Secret::trimmed(read_secret()?.expose().to_string());
    if secret.is_empty() {
        return Err(CliError::usage(
            "no_key",
            "give the API key on standard input",
        ));
    }
    let model_used = model.unwrap_or(service.models[0].id);
    let data = json!({"company": service.company, "model": model_used, "dry_run": cx.dry_run});
    if cx.dry_run {
        return Ok(Outcome::new(data, "dry run: the key was not tried or kept"));
    }
    Hosted::new(service, Profile::default(), secret.clone(), cx.log.clone())
        .check_key()
        .await
        .map_err(ai_error)?;
    if key::save(service, secret).await == key::Kept::Session {
        return Err(no_store());
    }
    let (file, mut settings) = cx.settings()?;
    settings.ai.add_service(service, model);
    super::settings::save(&file, &settings)?;
    Ok(Outcome::new(
        data,
        format!(
            "{0} is ready ({model_used}); each request is charged to your {0} account",
            service.company
        ),
    ))
}

pub async fn remove(cx: &Context) -> Result<Outcome, CliError> {
    let service: &'static Service = &anthropic::SERVICE;
    let data = json!({"company": service.company, "dry_run": cx.dry_run});
    cx.confirm(
        format!("this forgets the {} API key", service.company),
        data.clone(),
    )?;
    if cx.dry_run {
        return Ok(Outcome::new(data, "dry run: the key was not removed"));
    }
    key::forget(service).await.map_err(|e| {
        CliError::new(exit::REFUSED, "key_store", e.to_string())
            .hint("unlock the system's password store, then run this again")
    })?;
    let (file, mut settings) = cx.settings()?;
    settings.ai.remove_service(service);
    super::settings::save(&file, &settings)?;
    Ok(Outcome::new(
        data,
        format!("the {} API key was removed", service.company),
    ))
}

/// `ai status` for a profile that asks a hosted service: whether its key is there, never the key.
pub async fn status(service: &'static Service, mut d: Value) -> Result<Outcome, CliError> {
    let found = matches!(key::load(service).await, Ok(Some(_)));
    d["found"] = json!(true);
    d["signed_in"] = json!(found);
    d["company"] = json!(service.company);
    d["billing"] = json!("api-key");
    let profile = d["profile"].as_str().unwrap_or_default();
    let human = format!(
        "AI assistance: on ({profile})\nAPI key: {}",
        if found { "kept" } else { "missing" }
    );
    Ok(Outcome::new(d, human))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::Wait as _;

    #[test]
    fn the_hosted_service_shows_in_the_status_without_its_key() {
        let service = &anthropic::SERVICE;
        let o = status(service, json!({"profile": "Anthropic API"}))
            .wait()
            .unwrap();
        assert_eq!(o.data["signed_in"], false);
        key::save(service, Secret::typed("made-up-key".into())).wait();
        let o = status(service, json!({"profile": "Anthropic API"}))
            .wait()
            .unwrap();
        assert_eq!(o.data["signed_in"], true);
        assert!(!format!("{} {}", o.data, o.human).contains("made-up-key"));
    }
}
