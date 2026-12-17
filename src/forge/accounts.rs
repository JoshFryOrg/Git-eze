//! Accounts per provider (plan `forges`, F2). Each backend that has accounts keeps the extra ones
//! in config folders of its own CLI under `<data>/forge-accounts/<backend>/<n>`, handed to the CLI
//! by its config-folder variable (`GH_CONFIG_DIR` for gh). The CLI keeps the token; the app reads
//! logins only. Folders made before F2 (`<data>/gh-accounts/<n>`) are moved by [`migrate`], and
//! the saved choices that point at them are rewritten by [`rewrite_saved_paths`].

use std::path::{Path, PathBuf};

use super::ForgeKind;
pub use super::github::permissions::Feature;

/// The folder, under the app's data folder, holding every provider's account folders.
pub const ACCOUNTS_DIR: &str = "forge-accounts";
/// Where GitHub accounts lived before F2.
pub const LEGACY_GH_DIR: &str = "gh-accounts";

/// `<data>/forge-accounts/<backend>`.
pub fn accounts_dir(data_dir: &Path, kind: ForgeKind) -> PathBuf {
    data_dir.join(ACCOUNTS_DIR).join(kind.key())
}

/// The environment variable a backend's CLI reads its config folder from; `None` for a backend
/// with no accounts.
pub fn config_env(kind: ForgeKind) -> Option<&'static str> {
    match kind {
        ForgeKind::GitHub => Some(super::github::accounts::CONFIG_DIR_ENV),
        ForgeKind::GitLab => Some(super::gitlab::CONFIG_DIR_ENV),
        ForgeKind::AzureDevOps => Some(super::azure::CONFIG_DIR_ENV),
        ForgeKind::Gitea => Some(super::gitea::CONFIG_DIR_ENV),
        ForgeKind::Bitbucket | ForgeKind::Plain => None,
    }
}

/// The smallest token permissions for `features` on one backend, as (name, access) pairs in the
/// provider's own words: one pure table per backend. Plain git has no tokens: empty.
pub fn minimum_permissions(
    kind: ForgeKind,
    features: &[Feature],
) -> Vec<(&'static str, &'static str)> {
    match kind {
        ForgeKind::GitHub => super::github::permissions::minimum(features)
            .into_iter()
            .map(|(p, a)| (p.name(), a.name()))
            .collect(),
        ForgeKind::GitLab => super::gitlab::permissions::minimum(features),
        ForgeKind::AzureDevOps => super::azure::permissions::minimum(features),
        ForgeKind::Gitea => super::gitea::minimum_scopes(features),
        ForgeKind::Bitbucket | ForgeKind::Plain => Vec::new(),
    }
}

/// The app's account folders for `kind` under `data_dir`, sorted by name.
pub fn managed_dirs(data_dir: &Path, kind: ForgeKind) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(accounts_dir(data_dir, kind))
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    dirs.sort();
    dirs
}

/// Every signed-in account of the providers other than GitHub (whose list is
/// `github::accounts::list`, kept apart for the GitHub-only screens), for the account switcher
/// and the "needs sign-in" check. Logins only; runs each CLI in the background.
pub async fn list_others(
    settings: &crate::app::settings::Settings,
    log: &crate::git::CommandLog,
    data_dir: Option<&Path>,
    remotes: &[super::RemoteForge],
) -> Vec<super::github::accounts::Account> {
    let mut hosts = super::gitlab::account_hosts(&settings.forge_hosts);
    for h in account_keys(remotes, ForgeKind::GitLab) {
        if !hosts.contains(&h) {
            hosts.push(h);
        }
    }
    let mut out = super::gitlab::list_accounts(
        &settings.forge_program(ForgeKind::GitLab),
        log,
        data_dir,
        &hosts,
    )
    .await;
    let mut tea_hosts = super::gitea::account_hosts(&settings.forge_hosts);
    for h in account_keys(remotes, ForgeKind::Gitea) {
        if !tea_hosts.contains(&h) {
            tea_hosts.push(h);
        }
    }
    out.extend(
        super::gitea::list_accounts(
            &settings.forge_program(ForgeKind::Gitea),
            log,
            data_dir,
            &tea_hosts,
        )
        .await,
    );
    let orgs = account_keys(remotes, ForgeKind::AzureDevOps);
    if !orgs.is_empty() {
        out.extend(
            super::azure::list_accounts(
                &settings.forge_program(ForgeKind::AzureDevOps),
                log,
                data_dir,
                &orgs,
            )
            .await,
        );
    }
    out
}

/// What accounts of a remote are read and matched by: its host for GitLab, its organisation's
/// URL for Azure DevOps; `None` for GitHub (listed apart) and plain git.
pub fn account_key(r: &super::RemoteForge) -> Option<String> {
    match r.kind {
        ForgeKind::GitLab => Some(
            r.host
                .clone()
                .unwrap_or_else(|| super::gitlab::DEFAULT_HOST.into()),
        ),
        ForgeKind::AzureDevOps => super::azure::org_url_of(r.host.as_deref(), &r.repo),
        ForgeKind::Gitea => Some(
            r.host
                .clone()
                .unwrap_or_else(|| super::gitea::DEFAULT_HOST.into()),
        ),
        ForgeKind::Bitbucket | ForgeKind::GitHub | ForgeKind::Plain => None,
    }
}

/// The distinct [`account_key`]s of `kind` among `remotes`.
pub fn account_keys(remotes: &[super::RemoteForge], kind: ForgeKind) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for k in remotes
        .iter()
        .filter(|r| r.kind == kind)
        .filter_map(account_key)
    {
        if !out.contains(&k) {
            out.push(k);
        }
    }
    out
}

/// Whether "Add account" is off for a host that already has `existing` accounts: the provider's
/// CLI keeps one sign-in per host (GitLab's keyring, plan D5 B), so a second would act as the first.
pub fn add_refused(kind: ForgeKind, existing: &[super::github::accounts::Account]) -> bool {
    !kind.capabilities().many_accounts_per_host && !existing.is_empty()
}

/// The provider's public host, which accounts list as `host: None`.
pub fn public_host(kind: ForgeKind) -> &'static str {
    match kind {
        ForgeKind::GitHub => "github.com",
        ForgeKind::GitLab => super::gitlab::DEFAULT_HOST,
        // Azure DevOps accounts are per organisation: `host` is always the organisation's URL.
        ForgeKind::AzureDevOps => "",
        ForgeKind::Gitea => super::gitea::DEFAULT_HOST,
        ForgeKind::Bitbucket => "bitbucket.org",
        ForgeKind::Plain => "",
    }
}

/// The accounts of one provider host out of a mixed list: `kind` and `host` (`None` is the
/// provider's public host) both match.
pub fn for_host(
    list: &[super::github::accounts::Account],
    kind: ForgeKind,
    host: Option<&str>,
    public_host: &str,
) -> Vec<super::github::accounts::Account> {
    let want = host.filter(|h| !h.eq_ignore_ascii_case(public_host));
    list.iter()
        .filter(|a| a.kind == kind && a.host.as_deref() == want)
        .cloned()
        .collect()
}

/// The saved account folder for a repository on a backend other than GitHub (GitHub's own
/// choice, with its fallbacks, is `github::accounts::shown_account`): the chosen folder only when
/// it was made for `kind`, so a GitHub folder is never handed to another provider's CLI.
pub fn chosen_dir(
    kind: ForgeKind,
    prefs: &crate::app::settings::RepoPrefs,
    data_dir: Option<&Path>,
) -> Option<PathBuf> {
    let dir = prefs.gh_account.as_ref()?.config_dir.clone()?;
    let base = accounts_dir(data_dir?, kind);
    dir.starts_with(&base).then_some(dir)
}

/// Moves `<data>/gh-accounts/<n>` to `<data>/forge-accounts/github/<n>` (a free number when the
/// name is taken) and removes the emptied old folder. Returns each (old, new) move. Runs once at
/// start, before any gh call; a folder that cannot be moved stays where it is and keeps working,
/// because the saved choice still points at it.
pub fn migrate(data_dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let old = data_dir.join(LEGACY_GH_DIR);
    let Ok(rd) = std::fs::read_dir(&old) else {
        return Vec::new();
    };
    let new_base = accounts_dir(data_dir, ForgeKind::GitHub);
    if std::fs::create_dir_all(&new_base).is_err() {
        return Vec::new();
    }
    let mut from: Vec<PathBuf> = rd
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    from.sort();
    let mut moves = Vec::new();
    for src in from {
        let name = src.file_name().map(PathBuf::from).unwrap_or_default();
        let mut dst = new_base.join(&name);
        if dst.exists() {
            dst = (1u32..)
                .map(|n| new_base.join(n.to_string()))
                .find(|p| !p.exists())
                .expect("a free number");
        }
        if std::fs::rename(&src, &dst).is_ok() {
            moves.push((src, dst));
        }
    }
    let _ = std::fs::remove_dir(&old); // only when empty
    moves
}

/// Points saved account choices at their moved folders.
pub fn rewrite_saved_paths(
    settings: &mut crate::app::settings::Settings,
    moves: &[(PathBuf, PathBuf)],
) -> bool {
    let mut changed = false;
    for prefs in settings.repos.values_mut() {
        if let Some(dir) = prefs
            .gh_account
            .as_mut()
            .and_then(|a| a.config_dir.as_mut())
            && let Some((_, new)) = moves.iter().find(|(old, _)| old == dir)
        {
            *dir = new.clone();
            changed = true;
        }
    }
    changed
}

/// [`migrate`] then [`rewrite_saved_paths`] on the saved settings, for start-up.
pub fn migrate_and_save(data_dir: &Path) {
    let moves = migrate(data_dir);
    if moves.is_empty() {
        return;
    }
    let mut s = crate::app::settings::Settings::load();
    if rewrite_saved_paths(&mut s, &moves) {
        s.save();
    }
}

/// What the app and the command line both run before their first provider call: the old account
/// folders under the app's data folder are moved and the saved choices follow ([`migrate_and_save`]).
pub fn migrate_at_start() {
    if let Some(data) = crate::app::settings::data_dir() {
        migrate_and_save(&data);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::settings::{GhAccount, Settings};

    #[test]
    fn gitlab_allows_one_app_account_per_host() {
        let one = vec![super::super::github::accounts::Account {
            kind: ForgeKind::GitLab,
            login: "me".into(),
            host: None,
            config_dir: Some("1".into()),
        }];
        assert!(add_refused(ForgeKind::GitLab, &one));
        assert!(!add_refused(ForgeKind::GitLab, &[]));
        // GitHub and Azure DevOps keep a token per folder or organisation: more are allowed.
        assert!(!add_refused(ForgeKind::GitHub, &one));
        assert!(!add_refused(ForgeKind::AzureDevOps, &one));
    }

    #[test]
    fn old_gh_folders_move_under_the_provider_and_choices_follow() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path();
        for n in ["1", "2"] {
            std::fs::create_dir_all(d.join(LEGACY_GH_DIR).join(n)).unwrap();
            std::fs::write(d.join(LEGACY_GH_DIR).join(n).join("hosts.yml"), n).unwrap();
        }
        // A folder already at the new place keeps its number; the moved one takes a free one.
        std::fs::create_dir_all(accounts_dir(d, ForgeKind::GitHub).join("2")).unwrap();
        let moves = migrate(d);
        assert_eq!(moves.len(), 2);
        let gh = accounts_dir(d, ForgeKind::GitHub);
        assert_eq!(
            std::fs::read_to_string(gh.join("1").join("hosts.yml")).unwrap(),
            "1"
        );
        assert_eq!(
            std::fs::read_to_string(gh.join("3").join("hosts.yml")).unwrap(),
            "2"
        );
        assert!(
            !d.join(LEGACY_GH_DIR).exists(),
            "the emptied old folder is gone"
        );
        assert!(migrate(d).is_empty(), "runs once");

        let mut s = Settings::default();
        s.update_repo(Path::new("/r"), |p| {
            p.gh_account = Some(GhAccount {
                login: "work".into(),
                config_dir: Some(d.join(LEGACY_GH_DIR).join("2")),
            })
        });
        s.update_repo(Path::new("/own"), |p| {
            p.gh_account = Some(GhAccount {
                login: "me".into(),
                config_dir: None,
            })
        });
        assert!(rewrite_saved_paths(&mut s, &moves));
        assert_eq!(
            s.repo(Path::new("/r")).gh_account.unwrap().config_dir,
            Some(gh.join("3"))
        );
        assert_eq!(
            s.repo(Path::new("/own")).gh_account.unwrap().config_dir,
            None
        );
    }

    #[test]
    fn the_permission_table_is_per_backend() {
        let gh = minimum_permissions(ForgeKind::GitHub, &[Feature::Push, Feature::ViewPulls]);
        assert_eq!(gh[0], ("Metadata", "Read-only"));
        assert!(gh.contains(&("Contents", "Read and write")));
        assert!(minimum_permissions(ForgeKind::Plain, &[Feature::Push]).is_empty());
        assert_eq!(config_env(ForgeKind::GitHub), Some("GH_CONFIG_DIR"));
        assert_eq!(config_env(ForgeKind::Plain), None);
        assert_eq!(config_env(ForgeKind::GitLab), Some("GLAB_CONFIG_DIR"));
        let gl = minimum_permissions(ForgeKind::GitLab, &[Feature::Push, Feature::ViewPulls]);
        assert_eq!(
            gl,
            [
                ("read_api", "Read-only"),
                ("read_user", "Read-only"),
                ("write_repository", "Read and write")
            ]
        );
    }

    #[test]
    fn accounts_are_picked_per_provider_and_host() {
        use crate::forge::github::accounts::Account;
        let a = |kind, login: &str, host: Option<&str>| Account {
            kind,
            login: login.into(),
            host: host.map(Into::into),
            config_dir: None,
        };
        let list = vec![
            a(ForgeKind::GitHub, "gh-me", None),
            a(ForgeKind::GitLab, "gl-me", None),
            a(ForgeKind::GitLab, "corp-me", Some("gitlab.corp")),
        ];
        let got = for_host(&list, ForgeKind::GitLab, Some("gitlab.com"), "gitlab.com");
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].login, "gl-me");
        let got = for_host(&list, ForgeKind::GitLab, Some("gitlab.corp"), "gitlab.com");
        assert_eq!(got[0].login, "corp-me");
        assert!(for_host(&list, ForgeKind::Plain, None, "").is_empty());

        let t = tempfile::tempdir().unwrap();
        let gl = accounts_dir(t.path(), ForgeKind::GitLab).join("1");
        let gh = accounts_dir(t.path(), ForgeKind::GitHub).join("1");
        let prefs = |dir: &Path| crate::app::settings::RepoPrefs {
            gh_account: Some(GhAccount {
                login: "x".into(),
                config_dir: Some(dir.to_path_buf()),
            }),
            ..Default::default()
        };
        assert_eq!(
            chosen_dir(ForgeKind::GitLab, &prefs(&gl), Some(t.path())),
            Some(gl.clone())
        );
        assert_eq!(
            chosen_dir(ForgeKind::GitLab, &prefs(&gh), Some(t.path())),
            None,
            "a GitHub folder never reaches glab"
        );
    }
}
