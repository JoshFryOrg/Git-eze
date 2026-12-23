//! A password, token or key on its way from the user to whoever keeps it (git's credential helper,
//! the system's credential store, one HTTPS header). It has no `Display` and no serialisation, its
//! `Debug` says nothing, and its bytes are overwritten when it is dropped, so it cannot reach a
//! log, an error, a settings file or a crash report by accident.

/// See the module's own words. Read with [`Secret::expose`], as late as possible.
pub struct Secret(Vec<u8>);

impl Secret {
    /// Takes `text` over; spaces and line ends around it (a paste brings them) are left out.
    pub fn trimmed(text: String) -> Self {
        let inner = text.trim().as_bytes().to_vec();
        wipe(text.into_bytes());
        Self(inner)
    }

    /// Takes `text` as typed: a password may begin or end with a space.
    pub fn typed(text: String) -> Self {
        Self(text.into_bytes())
    }

    pub fn expose(&self) -> &str {
        std::str::from_utf8(&self.0).unwrap_or_default()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Clone for Secret {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(***)")
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        wipe(std::mem::take(&mut self.0));
    }
}

/// Overwrites a buffer that held a secret before it is freed (best effort, no extra crate).
pub fn wipe(mut bytes: Vec<u8>) {
    bytes.iter_mut().for_each(|b| *b = 0);
    std::hint::black_box(&bytes);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_shows_itself() {
        let s = Secret::trimmed("  hunter2-made-up\n".into());
        assert_eq!(s.expose(), "hunter2-made-up");
        assert_eq!(
            format!("{s:?} {:?}", Some(s.clone())),
            "Secret(***) Some(Secret(***))"
        );
        assert_eq!(Secret::typed(" a b ".into()).expose(), " a b ");
        assert!(Secret::trimmed(" \n".into()).is_empty());
    }
}
