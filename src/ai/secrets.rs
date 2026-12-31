//! Secret-looking paths and lines, pure. A file that matches is never sent to a provider and is
//! listed in the preview as skipped ("looks like a secret"). Errs on the side of skipping.

/// Whether `path` names a file that usually holds a secret (`.env*`, keys, keystores,
/// credentials).
pub fn secret_path(path: &str) -> bool {
    let name = path
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(path)
        .to_ascii_lowercase();
    name == ".env"
        || name.starts_with(".env.")
        || name.starts_with("id_rsa")
        || name.starts_with("id_ed25519")
        || name.starts_with("id_ecdsa")
        || name.starts_with("credentials")
        || [".pem", ".key", ".p12", ".pfx", ".kdbx", ".keystore", ".jks"]
            .iter()
            .any(|ext| name.ends_with(ext))
}

/// The first secret-looking token in `text`, by kind (`"private key"`, `"AWS key"`, ...).
pub fn scan(text: &str) -> Option<&'static str> {
    text.lines().find_map(scan_line)
}

pub(crate) fn scan_line(line: &str) -> Option<&'static str> {
    if line.contains("-----BEGIN") && line.contains("PRIVATE KEY-----") {
        return Some("private key");
    }
    let b = line.as_bytes();
    for i in 0..b.len() {
        // Tokens start at a word boundary.
        if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
            continue;
        }
        // Every token starts with an ASCII letter; slicing inside a multi-byte character (an
        // arrow in a diff) would panic.
        if !line.is_char_boundary(i) {
            continue;
        }
        let rest = &line[i..];
        let run = |from: usize, ok: fn(u8) -> bool| {
            rest.as_bytes()[from..]
                .iter()
                .take_while(|c| ok(**c))
                .count()
        };
        let upper_digit = |c: u8| c.is_ascii_uppercase() || c.is_ascii_digit();
        let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
        let word_dash = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'-';
        if rest.starts_with("AKIA") && run(4, upper_digit) >= 16 {
            return Some("AWS key");
        }
        for p in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"] {
            if rest.starts_with(p) && run(p.len(), word) >= 20 {
                return Some("GitHub token");
            }
        }
        if rest.starts_with("sk-") && run(3, word_dash) >= 20 {
            return Some("API key");
        }
        for p in ["xoxb-", "xoxp-", "xoxa-", "xoxs-"] {
            if rest.starts_with(p) && run(p.len(), word_dash) >= 10 {
                return Some("Slack token");
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_with_multi_byte_characters_is_scanned_without_panicking() {
        assert_eq!(scan("x ↑ y é 中 ✓ format!(\"↑{ahead}\")"), None);
        assert_eq!(
            scan("↑ ghp_abcdefghijklmnopqrstuvwxyz0123"),
            Some("GitHub token")
        );
    }

    #[test]
    fn secret_paths() {
        for p in [
            ".env",
            "app/.env.local",
            "certs/server.pem",
            "a\\b\\deploy.KEY",
            "id_rsa",
            "id_rsa.pub",
            "credentials.json",
            "vault.kdbx",
            "store.p12",
        ] {
            assert!(secret_path(p), "{p}");
        }
        for p in [
            "src/env.rs",
            "environment.md",
            "keys.rs",
            "monkey.txt",
            ".envrc.md.txt",
        ] {
            assert!(!secret_path(p), "{p}");
        }
    }

    #[test]
    fn secret_lines() {
        assert_eq!(
            scan("+-----BEGIN RSA PRIVATE KEY-----"),
            Some("private key")
        );
        assert_eq!(
            scan("+-----BEGIN OPENSSH PRIVATE KEY-----"),
            Some("private key")
        );
        assert_eq!(scan("key = \"AKIAIOSFODNN7EXAMPLE\""), Some("AWS key"));
        assert_eq!(
            scan("token: ghp_abcdefghijklmnopqrstuvwxyz0123456789"),
            Some("GitHub token")
        );
        assert_eq!(
            scan("x=github_pat_11ABCDEFG0123456789_abcdefghijklmnop"),
            Some("GitHub token")
        );
        assert_eq!(
            scan("OPENAI=sk-proj-abcdefghijklmnopqrstuv"),
            Some("API key")
        );
        assert_eq!(scan("slack xoxb-1234567890-abcdef"), Some("Slack token"));
    }

    #[test]
    fn ordinary_code_is_not_a_secret() {
        for t in [
            "fn task-runner() {}",
            "let disk-space = 3;",
            "// see AKIA docs",
            "ghp_short",
            "-----BEGIN PUBLIC KEY-----",
            "risk-assessment-for-the-whole-team-now",
        ] {
            assert_eq!(scan(t), None, "{t}");
        }
    }
}
