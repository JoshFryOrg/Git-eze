//! Commit messages typed and not committed yet, one per repository folder, kept as TOML beside
//! the settings so closing the tab or the app does not lose them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::hub::key;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub summary: String,
    pub description: String,
}

impl Draft {
    pub fn is_empty(&self) -> bool {
        self.summary.trim().is_empty() && self.description.trim().is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Drafts {
    /// By folder, as `hub::key` writes it.
    messages: BTreeMap<String, Draft>,
    /// Changed since the file was written.
    #[serde(skip)]
    unsaved: bool,
}

impl Drafts {
    pub fn get(&self, root: &Path) -> Draft {
        self.messages.get(&key(root)).cloned().unwrap_or_default()
    }

    /// Keeps `draft` for `root`; an empty one is forgotten. Says whether anything changed.
    pub fn set(&mut self, root: &Path, draft: Draft) -> bool {
        let key = key(root);
        let changed = if draft.is_empty() {
            self.messages.remove(&key).is_some()
        } else {
            self.messages.insert(key, draft.clone()) != Some(draft)
        };
        self.unsaved |= changed;
        changed
    }

    pub fn file() -> Option<PathBuf> {
        super::settings::config_dir().map(|d| d.join("drafts.toml"))
    }

    /// A missing or broken file is no drafts.
    pub fn load_from(file: &Path) -> Self {
        let Ok(text) = std::fs::read_to_string(file) else {
            return Self::default();
        };
        toml::from_str(&text).unwrap_or_else(|e| {
            tracing::warn!("ignoring unreadable drafts {}: {e}", file.display());
            Self::default()
        })
    }

    /// Writes the file when something changed since the last time.
    pub fn save_to(&mut self, file: &Path) -> anyhow::Result<()> {
        if !self.unsaved {
            return Ok(());
        }
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(tmp, file)?;
        self.unsaved = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(summary: &str) -> Draft {
        Draft {
            summary: summary.into(),
            description: "why\nand how".into(),
        }
    }

    #[test]
    fn drafts_come_back_from_the_file_and_an_empty_one_is_forgotten() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("in/drafts.toml");
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        let mut d = Drafts::default();
        assert!(d.set(&a, draft("one")));
        assert!(!d.set(&a, draft("one")), "the same words change nothing");
        assert!(d.set(&b, draft("two")));
        d.save_to(&file).unwrap();
        let mut d = Drafts::load_from(&file);
        assert_eq!((d.get(&a), d.get(&b)), (draft("one"), draft("two")));
        assert!(d.set(&a, Draft::default()));
        d.save_to(&file).unwrap();
        let d = Drafts::load_from(&file);
        assert!(d.get(&a).is_empty());
        assert_eq!(d.get(&b), draft("two"));
    }

    #[test]
    fn a_broken_file_is_no_drafts() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("drafts.toml");
        std::fs::write(&file, "messages = 3").unwrap();
        assert_eq!(Drafts::load_from(&file), Drafts::default());
    }
}
