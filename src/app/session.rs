//! The last session: every window with its position, size and tabs, saved as TOML beside the
//! settings and reopened at start.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Session {
    pub windows: Vec<WindowSession>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowSession {
    /// Position and size in logical pixels; `None` lets the app centre the window.
    pub bounds: Option<Bounds>,
    pub maximized: bool,
    /// Repository folders, one per tab, in tab order. A tab with no repository is not kept.
    pub tabs: Vec<PathBuf>,
    /// The tab that was in front.
    pub active: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// The smallest window size restored, so a broken file never opens an unusable window.
const MIN_W: f32 = 480.;
const MIN_H: f32 = 320.;

impl Session {
    pub fn file() -> Option<PathBuf> {
        super::settings::config_dir().map(|d| d.join("session.toml"))
    }

    pub fn load() -> Self {
        Self::file()
            .map(|f| Self::load_from(&f))
            .unwrap_or_default()
    }

    /// A missing or broken file is an empty session; windows are cleaned up (see [`Self::clean`]).
    pub fn load_from(file: &Path) -> Self {
        let s: Self = std::fs::read_to_string(file)
            .ok()
            .and_then(|t| {
                toml::from_str(&t)
                    .map_err(|e| {
                        tracing::warn!("ignoring unreadable session {}: {e}", file.display())
                    })
                    .ok()
            })
            .unwrap_or_default();
        s.clean()
    }

    /// Drops windows with no tabs, keeps `active` in range and sizes sensible.
    pub fn clean(mut self) -> Self {
        self.windows.retain(|w| !w.tabs.is_empty());
        for w in &mut self.windows {
            w.active = w.active.min(w.tabs.len() - 1);
            if let Some(b) = &mut w.bounds {
                if !(b.x.is_finite()
                    && b.y.is_finite()
                    && b.width.is_finite()
                    && b.height.is_finite())
                {
                    w.bounds = None;
                } else {
                    b.width = b.width.max(MIN_W);
                    b.height = b.height.max(MIN_H);
                }
            }
        }
        self
    }

    pub fn save(&self) {
        if let Some(f) = Self::file()
            && let Err(e) = self.save_to(&f)
        {
            tracing::warn!("could not save the session to {}: {e}", f.display());
        }
    }

    pub fn save_to(&self, file: &Path) -> anyhow::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(tmp, file)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_window() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("session.toml");
        let s = Session {
            windows: vec![
                WindowSession {
                    bounds: Some(Bounds {
                        x: 10.,
                        y: 20.,
                        width: 1200.,
                        height: 800.,
                    }),
                    maximized: false,
                    tabs: vec!["/a b".into(), "/c".into()],
                    active: 1,
                },
                WindowSession {
                    bounds: None,
                    maximized: true,
                    tabs: vec!["/d".into()],
                    active: 0,
                },
            ],
        };
        s.save_to(&f).unwrap();
        assert_eq!(Session::load_from(&f), s);
        assert!(!tmp.path().join("session.toml.tmp").exists());
    }

    #[test]
    fn broken_or_odd_files_are_made_safe() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("session.toml");
        assert_eq!(Session::load_from(&f), Session::default());
        std::fs::write(&f, "windows = 7").unwrap();
        assert_eq!(Session::load_from(&f), Session::default());
        std::fs::write(
            &f,
            "[[windows]]\ntabs = []\n[[windows]]\ntabs = [\"/x\"]\nactive = 9\n[windows.bounds]\nx = 0.0\ny = 0.0\nwidth = 3.0\nheight = 2.0\n",
        )
        .unwrap();
        let s = Session::load_from(&f);
        assert_eq!(s.windows.len(), 1);
        assert_eq!(s.windows[0].active, 0);
        assert_eq!(s.windows[0].bounds.unwrap().width, MIN_W);
    }
}
