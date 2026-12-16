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
        ForgeKind::Plain => None,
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
        ForgeKind::Plain => Vec::new(),
    }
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
}
