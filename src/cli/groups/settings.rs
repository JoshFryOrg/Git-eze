//! `settings` and `theme`: the app's `Settings` (and a repository's `RepoPrefs` with `--repo`),
//! read and saved through the same `Settings::load_from` / `save_to` the app uses. Keys are the
//! TOML names in `settings.toml`; a nested key is dotted (`layout.sidebar_width`).

use serde_json::{Value, json};

use crate::app::settings::{RepoPrefs, Settings, ThemeChoice};
use crate::cli::args::{SettingsCmd, ThemeArg, ThemeCmd};
use crate::cli::context::Context;
use crate::cli::exit;
use crate::cli::output::{CliError, Outcome, flatten, plain};

pub async fn run(cmd: &SettingsCmd, cx: &Context) -> Result<Outcome, CliError> {
    match cmd {
        SettingsCmd::Path => path(),
        SettingsCmd::List => list(cx).await,
        SettingsCmd::Get { key } => get(cx, key).await,
        SettingsCmd::Set { key, value } => set(cx, key, value).await,
        SettingsCmd::Reset { key } => reset(cx, key.as_deref()).await,
    }
}

fn path() -> Result<Outcome, CliError> {
    use crate::app::settings::{CONFIG_DIR_ENV, cache_dir, config_dir, data_dir};
    let file = Settings::file();
    let overridden = crate::app::settings::env_var(CONFIG_DIR_ENV).is_some();
    let data = json!({
        "config_dir": config_dir(),
        "file": file,
        "cache_dir": cache_dir(),
        "data_dir": data_dir(),
        "overridden": overridden,
    });
    let human = format!(
        "settings file: {}{}",
        file.as_deref()
            .map_or("(none)".into(), |f| f.display().to_string()),
        if overridden {
            " (from GIT_EZE_CONFIG_DIR)"
        } else {
            ""
        }
    );
    Ok(Outcome::new(data, human))
}

/// Which settings a command works on: the app's, or one repository's.
enum Scope {
    App,
    Repo(std::path::PathBuf),
}

async fn scope(cx: &Context, settings: &Settings) -> Result<Scope, CliError> {
    if cx.repo_arg.is_none() {
        return Ok(Scope::App);
    }
    Ok(Scope::Repo(cx.repo(settings).await?.root))
}

fn to_value<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

fn current(settings: &Settings, scope: &Scope) -> Value {
    match scope {
        Scope::App => to_value(settings),
        Scope::Repo(root) => to_value(&settings.repo(root)),
    }
}

fn defaults(scope: &Scope) -> Value {
    match scope {
        Scope::App => to_value(&Settings::default()),
        Scope::Repo(_) => to_value(&RepoPrefs::default()),
    }
}

/// Writes `value` (the whole settings or repository object) back, if it parses as one.
fn store(settings: &mut Settings, scope: &Scope, value: Value) -> Result<(), String> {
    match scope {
        Scope::App => {
            *settings = serde_json::from_value(value).map_err(|e| e.to_string())?;
        }
        Scope::Repo(root) => {
            let prefs: RepoPrefs = serde_json::from_value(value).map_err(|e| e.to_string())?;
            settings.update_repo(root, |p| *p = prefs);
        }
    }
    Ok(())
}

pub(super) fn save(file: &std::path::Path, settings: &Settings) -> Result<(), CliError> {
    settings.save_to(file).map_err(|e| {
        CliError::new(
            exit::PRECONDITION,
            "save_failed",
            format!("could not save {}: {e}", file.display()),
        )
    })
}

fn lookup<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.')
        .try_fold(v, |v, part| v.as_object()?.get(part))
}

fn lookup_mut<'a>(v: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    key.split('.')
        .try_fold(v, |v, part| v.as_object_mut()?.get_mut(part))
}

fn unknown_key(key: &str, all: &Value) -> CliError {
    let mut keys = Vec::new();
    flatten("", all, &mut keys);
    let names: Vec<&str> = keys.iter().filter_map(|l| l.split(" = ").next()).collect();
    CliError::usage("unknown_key", format!("no setting is called {key:?}"))
        .hint(format!("known keys: {}", names.join(", ")))
}

fn scope_json(scope: &Scope) -> (Value, Value) {
    match scope {
        Scope::App => (json!("app"), Value::Null),
        Scope::Repo(root) => (json!("repo"), json!(root)),
    }
}

async fn list(cx: &Context) -> Result<Outcome, CliError> {
    let (_, settings) = cx.settings()?;
    let scope = scope(cx, &settings).await?;
    let value = current(&settings, &scope);
    let mut lines = Vec::new();
    flatten("", &value, &mut lines);
    let (name, repo) = scope_json(&scope);
    Ok(Outcome::new(
        json!({"scope": name, "repo": repo, "settings": value}),
        lines.join("\n"),
    ))
}

async fn get(cx: &Context, key: &str) -> Result<Outcome, CliError> {
    let (_, settings) = cx.settings()?;
    let scope = scope(cx, &settings).await?;
    let value = current(&settings, &scope);
    let found = lookup(&value, key)
        .cloned()
        .ok_or_else(|| unknown_key(key, &defaults(&scope)))?;
    let human = plain(&found);
    Ok(Outcome::new(json!({"key": key, "value": found}), human))
}

/// The text after `set <key>` as a value: JSON when it parses, else the text as a string.
pub fn parse_value(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_string()))
}

/// Sets `key` to `value` in the scope's object; returns whether anything changed.
fn apply(
    settings: &mut Settings,
    scope: &Scope,
    key: &str,
    value: Value,
) -> Result<bool, CliError> {
    let mut whole = current(settings, scope);
    // A key the defaults have but the current object lacks (a `None` the TOML left out) is
    // still known.
    if lookup(&whole, key).is_none() && lookup(&defaults(scope), key).is_none() {
        return Err(unknown_key(key, &defaults(scope)));
    }
    let slot = match lookup_mut(&mut whole, key) {
        Some(slot) => slot,
        None => {
            let (parent, last) = key.rsplit_once('.').unwrap_or(("", key));
            let obj = if parent.is_empty() {
                Some(&mut whole)
            } else {
                lookup_mut(&mut whole, parent)
            };
            let obj = obj
                .and_then(Value::as_object_mut)
                .ok_or_else(|| unknown_key(key, &defaults(scope)))?;
            obj.entry(last.to_string()).or_insert(Value::Null)
        }
    };
    if *slot == value {
        return Ok(false);
    }
    *slot = value.clone();
    store(settings, scope, whole).map_err(|e| {
        CliError::usage(
            "bad_value",
            format!("{} is not a value {key} can take: {e}", plain(&value)),
        )
    })?;
    Ok(true)
}

async fn set(cx: &Context, key: &str, text: &str) -> Result<Outcome, CliError> {
    let (file, mut settings) = cx.settings()?;
    let scope = scope(cx, &settings).await?;
    let value = parse_value(text);
    let changed = apply(&mut settings, &scope, key, value)?;
    // What was stored, after the settings type read it back (`"Dark"` cannot sneak in).
    let stored = lookup(&current(&settings, &scope), key)
        .cloned()
        .unwrap_or(Value::Null);
    if changed && !cx.dry_run {
        save(&file, &settings)?;
    }
    let human = match (changed, cx.dry_run) {
        (false, _) => format!("{key} is already {}", plain(&stored)),
        (true, true) => format!("would set {key} = {}", plain(&stored)),
        (true, false) => format!("{key} = {}", plain(&stored)),
    };
    Ok(Outcome::new(
        json!({"key": key, "value": stored, "changed": changed, "dry_run": cx.dry_run}),
        human,
    ))
}

async fn reset(cx: &Context, key: Option<&str>) -> Result<Outcome, CliError> {
    let (file, mut settings) = cx.settings()?;
    let scope = scope(cx, &settings).await?;
    let defaults = defaults(&scope);
    let Some(key) = key else {
        // Every setting: list what would change, and ask for --yes.
        let now = current(&settings, &scope);
        let mut diff = Vec::new();
        differing("", &now, &defaults, &mut diff);
        let data = json!({"keys": diff, "changed": !diff.is_empty(), "dry_run": cx.dry_run});
        if diff.is_empty() {
            return Ok(Outcome::new(
                data,
                "every setting is already at its default",
            ));
        }
        if cx.dry_run {
            return Ok(Outcome::new(
                data,
                format!("would reset: {}", diff.join(", ")),
            ));
        }
        if !cx.yes {
            return Err(CliError::new(
                exit::NEEDS_CONFIRM,
                "needs_confirm",
                format!("this resets {} settings: {}", diff.len(), diff.join(", ")),
            )
            .hint("add --yes to reset them, or name one key")
            .with_data(data));
        }
        match &scope {
            Scope::App => {
                // The repository lists are the user's, not settings: kept.
                let keep = (
                    settings.recent.clone(),
                    settings.pinned.clone(),
                    settings.repos.clone(),
                );
                settings = Settings::default();
                (settings.recent, settings.pinned, settings.repos) = keep;
            }
            Scope::Repo(root) => settings.update_repo(root, |p| *p = RepoPrefs::default()),
        }
        save(&file, &settings)?;
        return Ok(Outcome::new(data, format!("reset: {}", diff.join(", "))));
    };
    let value = lookup(&defaults, key)
        .cloned()
        .ok_or_else(|| unknown_key(key, &defaults))?;
    let changed = apply(&mut settings, &scope, key, value.clone())?;
    if changed && !cx.dry_run {
        save(&file, &settings)?;
    }
    let human = if changed {
        format!(
            "{}{key} = {}",
            if cx.dry_run { "would reset " } else { "" },
            plain(&value)
        )
    } else {
        format!("{key} is already its default")
    };
    Ok(Outcome::new(
        json!({"keys": [key], "changed": changed, "dry_run": cx.dry_run}),
        human,
    ))
}

/// The dotted keys where `now` differs from `default` (leaves only). The repository lists
/// (`recent`, `pinned`, `repos`) are left out: `reset` keeps them.
fn differing(prefix: &str, now: &Value, default: &Value, out: &mut Vec<String>) {
    match (now, default) {
        (Value::Object(a), Value::Object(b)) => {
            let mut keys: Vec<&String> = a.keys().chain(b.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                if prefix.is_empty() && matches!(k.as_str(), "recent" | "pinned" | "repos") {
                    continue;
                }
                let key = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                let null = Value::Null;
                differing(
                    &key,
                    a.get(k).unwrap_or(&null),
                    b.get(k).unwrap_or(&null),
                    out,
                );
            }
        }
        (a, b) if a != b => out.push(prefix.to_string()),
        _ => {}
    }
}

fn theme_word(t: ThemeChoice) -> String {
    plain(&to_value(&t))
}

pub fn theme(cmd: &ThemeCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (file, mut settings) = cx.settings()?;
    let before = settings.theme;
    let wanted = match cmd {
        ThemeCmd::Get => {
            let word = theme_word(before);
            return Ok(Outcome::new(json!({"theme": word}), word));
        }
        ThemeCmd::Set { theme } => match theme {
            ThemeArg::Dark => ThemeChoice::Dark,
            ThemeArg::Light => ThemeChoice::Light,
            ThemeArg::Midnight => ThemeChoice::Midnight,
            ThemeArg::Paper => ThemeChoice::Paper,
            ThemeArg::System => ThemeChoice::System,
        },
        ThemeCmd::Toggle => before.next(),
    };
    let changed = wanted != before;
    settings.theme = wanted;
    if changed && !cx.dry_run {
        save(&file, &settings)?;
    }
    let word = theme_word(wanted);
    let human = match (changed, cx.dry_run) {
        (false, _) => format!("the theme is already {word}"),
        (true, true) => format!("would set the theme to {word}"),
        (true, false) => format!("theme: {word}"),
    };
    Ok(Outcome::new(
        json!({"theme": word, "changed": changed, "dry_run": cx.dry_run}),
        human,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_json_or_plain_text() {
        assert_eq!(parse_value("true"), json!(true));
        assert_eq!(parse_value("120"), json!(120));
        assert_eq!(parse_value("null"), Value::Null);
        assert_eq!(parse_value("light"), json!("light"));
        assert_eq!(parse_value("\"true\""), json!("true"));
    }

    #[test]
    fn set_checks_the_key_and_the_value_type() {
        let mut s = Settings::default();
        assert!(apply(&mut s, &Scope::App, "ui_scale", json!(120)).unwrap());
        assert_eq!(s.ui_scale, 120);
        assert!(!apply(&mut s, &Scope::App, "ui_scale", json!(120)).unwrap());
        assert_eq!(
            apply(&mut s, &Scope::App, "nope", json!(1))
                .unwrap_err()
                .code,
            "unknown_key"
        );
        assert_eq!(
            apply(&mut s, &Scope::App, "theme", json!("purple"))
                .unwrap_err()
                .code,
            "bad_value"
        );
        // A `None` field (left out of the TOML) can be set, and nested keys work.
        assert!(apply(&mut s, &Scope::App, "ui_font", json!("Inter")).unwrap());
        assert_eq!(s.ui_font.as_deref(), Some("Inter"));
        assert!(apply(&mut s, &Scope::App, "layout.sidebar_folded", json!(true)).unwrap());
        assert!(s.layout.sidebar_folded);
    }

    #[test]
    fn reset_lists_only_changed_settings_and_skips_the_repository_lists() {
        let mut s = Settings {
            ui_scale: 150,
            ..Settings::default()
        };
        s.touch_recent(std::path::Path::new("/r"));
        let mut out = Vec::new();
        differing("", &to_value(&s), &to_value(&Settings::default()), &mut out);
        assert_eq!(out, vec!["ui_scale".to_string()]);
    }
}
