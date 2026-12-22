//! Where a hosted service's key is kept: the system's own store (Windows Credential Manager,
//! macOS Keychain, the Secret Service on Linux) under "Git-eze", or, when the system has none,
//! this run's memory, which the caller says. Never a file or a setting of the app's. The store
//! can wait for the user to unlock it, so every call is awaited off the UI thread and made on a
//! user action only.
//!
//! With `GIT_EZE_DATA_DIR` set (throwaway data: a test run, another profile) the system's store,
//! which is the user's one real one, is left alone.

use std::collections::HashMap;

use crate::ai::hosted::Service;
use crate::secret::Secret;

/// Who keeps a key that was just saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    System,
    /// Until the app closes.
    Session,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("The system's password store could not be opened.")]
pub struct KeyError;

type Memory = HashMap<&'static str, Secret>;

/// Whether the system has a store to keep a key in.
pub async fn store_found() -> bool {
    crate::offload::unblock(system::found).await
}

/// Keeps `key`, replacing an earlier one.
pub async fn save(service: &'static Service, key: Secret) -> Kept {
    crate::offload::unblock(move || {
        let id = service.kind.id();
        if system::save(id, &key) {
            session(|m| m.remove(id));
            return Kept::System;
        }
        // An older one the store would not replace must not come back later.
        let _ = system::forget(id);
        session(|m| m.insert(id, key));
        Kept::Session
    })
    .await
}

/// The kept key; `None` when there is none.
pub async fn load(service: &'static Service) -> Result<Option<Secret>, KeyError> {
    crate::offload::unblock(move || {
        let id = service.kind.id();
        match session(|m| m.get(id).cloned()) {
            Some(k) => Ok(Some(k)),
            None => system::load(id),
        }
    })
    .await
}

/// Removes the key from wherever it is; one that is not there is no error.
pub async fn forget(service: &'static Service) -> Result<(), KeyError> {
    crate::offload::unblock(move || {
        let id = service.kind.id();
        session(|m| m.remove(id));
        system::forget(id)
    })
    .await
}

#[cfg(not(test))]
fn session<T>(f: impl FnOnce(&mut Memory) -> T) -> T {
    static KEYS: std::sync::LazyLock<std::sync::Mutex<Memory>> =
        std::sync::LazyLock::new(Default::default);
    f(&mut KEYS.lock().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(not(test))]
mod system {
    use keyring::v1::{Entry, Error};

    use super::KeyError;
    use crate::app::settings::{DATA_DIR_ENV, env_var};
    use crate::secret::Secret;

    /// The name the entry shows under in the system's own list.
    const OWNER: &str = "Git-eze";

    fn entry(id: &str) -> Option<Entry> {
        if env_var(DATA_DIR_ENV).is_some() {
            return None;
        }
        Entry::new(OWNER, &format!("{id}-api-key")).ok()
    }

    pub fn found() -> bool {
        entry("any").is_some()
    }

    /// Whether the store took it, read back to be sure.
    pub fn save(id: &str, key: &Secret) -> bool {
        let Some(e) = entry(id) else { return false };
        e.set_password(key.expose()).is_ok()
            && load(id).is_ok_and(|k| k.is_some_and(|k| k.expose() == key.expose()))
    }

    // The library's errors are dropped, not passed on: one of them carries the stored bytes.
    pub fn load(id: &str) -> Result<Option<Secret>, KeyError> {
        let Some(e) = entry(id) else { return Ok(None) };
        match e.get_password() {
            Ok(k) => Ok(Some(Secret::typed(k))),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(KeyError),
        }
    }

    pub fn forget(id: &str) -> Result<(), KeyError> {
        let Some(e) = entry(id) else { return Ok(()) };
        match e.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err(KeyError),
        }
    }
}

#[cfg(test)]
thread_local! {
    static SESSION: std::cell::RefCell<Memory> = std::cell::RefCell::default();
}

#[cfg(test)]
fn session<T>(f: impl FnOnce(&mut Memory) -> T) -> T {
    SESSION.with_borrow_mut(f)
}

/// Tests keep keys in the test's own thread, never in the machine's store.
#[cfg(test)]
pub(crate) mod system {
    use super::{KeyError, Memory};
    use crate::secret::Secret;

    thread_local! {
        /// `None`: a system without a store.
        static STORE: std::cell::RefCell<Option<Memory>> =
            std::cell::RefCell::new(Some(Memory::new()));
    }

    pub(crate) fn remove_store() {
        STORE.set(None);
    }

    pub fn found() -> bool {
        STORE.with_borrow(Option::is_some)
    }

    pub fn save(id: &'static str, key: &Secret) -> bool {
        STORE.with_borrow_mut(|s| s.as_mut().map(|s| s.insert(id, key.clone())).is_some())
    }

    pub fn load(id: &str) -> Result<Option<Secret>, KeyError> {
        Ok(STORE.with_borrow(|s| s.as_ref()?.get(id).cloned()))
    }

    pub fn forget(id: &str) -> Result<(), KeyError> {
        STORE.with_borrow_mut(|s| s.as_mut().map(|s| s.remove(id)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::hosted::anthropic::SERVICE;
    use crate::git::Wait as _;

    fn kept() -> Option<String> {
        let k = load(&SERVICE).wait().unwrap();
        k.map(|k| k.expose().to_string())
    }

    #[test]
    fn kept_by_the_system_or_for_the_session_and_forgotten_from_both() {
        let key = || Secret::typed("made-up".into());
        assert_eq!(kept(), None);
        assert_eq!(save(&SERVICE, key()).wait(), Kept::System);
        assert_eq!(kept().as_deref(), Some("made-up"));
        assert!(session(|m| m.is_empty()));
        forget(&SERVICE).wait().unwrap();
        assert_eq!(kept(), None);

        system::remove_store();
        assert!(!store_found().wait());
        assert_eq!(save(&SERVICE, key()).wait(), Kept::Session);
        assert_eq!(kept().as_deref(), Some("made-up"));
        forget(&SERVICE).wait().unwrap();
        assert_eq!(kept(), None);
    }
}
