//! Argument vectors and environment for `claude`, pure. Every flag was checked against
//! `claude --help` (2.1.346) and code.claude.com/docs/en/headless on 2026-12-16.

use std::ffi::OsString;
use std::path::Path;

/// The one fixed system prompt (it replaces Claude Code's agent prompt). The task's own
/// instructions travel on stdin with the data, so nothing about the user's work is in argv.
pub const SYSTEM_PROMPT: &str = "You are a careful assistant inside a desktop Git client. The input holds \
your task's instructions followed by the data. You have no tools. Answer only through the structured \
output, in the language of the data's text, and never ask questions.";

/// What varies between calls.
#[derive(Clone, Debug, Default)]
pub struct CallOptions<'a> {
    /// The task's JSON Schema, one line.
    pub schema: &'a str,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
    /// Passed only for API-key sign-ins (D6).
    pub max_budget_usd: Option<f64>,
    /// `--safe-mode`: no CLAUDE.md, skills, plugins, hooks or MCP servers. Off only when the
    /// profile opted in to the repository folder (D4).
    pub safe_mode: bool,
}

/// `claude -p ...` for one request. Input goes on stdin.
pub fn call(o: &CallOptions) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        // stream-json needs --verbose; partial messages give the text as it is written.
        "--verbose",
        "--include-partial-messages",
        "--json-schema",
        o.schema,
        // No built-in tool at all, and anything that would ask is refused.
        "--tools",
        "",
        "--permission-mode",
        "dontAsk",
        "--no-session-persistence",
        // No MCP server unless --mcp-config names one, which we never pass.
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--system-prompt",
        SYSTEM_PROMPT,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if o.safe_mode {
        a.push("--safe-mode".into());
    }
    if let Some(m) = o.model.filter(|m| !m.is_empty()) {
        a.extend(["--model".into(), m.into()]);
    }
    if let Some(e) = o.effort.filter(|e| !e.is_empty()) {
        a.extend(["--effort".into(), e.into()]);
    }
    if let Some(b) = o.max_budget_usd {
        a.extend(["--max-budget-usd".into(), format!("{b:.2}")]);
    }
    a
}

/// `claude auth status --json` (exits 1 when signed out).
pub fn status() -> Vec<String> {
    ["auth", "status", "--json"].map(String::from).to_vec()
}

/// `claude auth login`: `--console` for API billing, else a Claude subscription.
pub fn login(console: bool) -> Vec<String> {
    let how = if console { "--console" } else { "--claudeai" };
    ["auth", "login", how].map(String::from).to_vec()
}

/// The environment of every call: the account folder when the profile has one, and no
/// auto-update, telemetry or error reports from the app's calls. Never a key or token.
pub fn env(account_dir: Option<&Path>) -> Vec<(OsString, OsString)> {
    let mut e = vec![(
        OsString::from("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"),
        OsString::from("1"),
    )];
    if let Some(d) = account_dir {
        e.push((
            OsString::from("CLAUDE_CONFIG_DIR"),
            d.as_os_str().to_owned(),
        ));
    }
    e
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(a: &[String], flag: &str) -> usize {
        a.iter()
            .position(|x| x == flag)
            .unwrap_or_else(|| panic!("{flag} missing"))
    }

    #[test]
    fn a_call_has_no_tools_no_session_and_no_customisations() {
        let a = call(&CallOptions {
            schema: "{\"type\":\"object\"}",
            safe_mode: true,
            ..Default::default()
        });
        assert_eq!(a[0], "-p");
        assert_eq!(a[pos(&a, "--tools") + 1], "");
        assert_eq!(a[pos(&a, "--permission-mode") + 1], "dontAsk");
        assert_eq!(a[pos(&a, "--output-format") + 1], "stream-json");
        assert_eq!(a[pos(&a, "--json-schema") + 1], "{\"type\":\"object\"}");
        for f in [
            "--no-session-persistence",
            "--strict-mcp-config",
            "--disable-slash-commands",
            "--safe-mode",
            "--verbose",
        ] {
            pos(&a, f);
        }
        assert!(!a.iter().any(|x| x == "--model" || x == "--max-budget-usd"));
        assert!(
            !a.iter().any(|x| x == "--bare"),
            "--bare skips the subscription login"
        );
    }

    #[test]
    fn optional_flags_only_when_set() {
        let a = call(&CallOptions {
            schema: "{}",
            model: Some("sonnet"),
            effort: Some("low"),
            max_budget_usd: Some(0.5),
            safe_mode: false,
        });
        assert_eq!(a[pos(&a, "--model") + 1], "sonnet");
        assert_eq!(a[pos(&a, "--effort") + 1], "low");
        assert_eq!(a[pos(&a, "--max-budget-usd") + 1], "0.50");
        assert!(
            !a.iter().any(|x| x == "--safe-mode"),
            "repository folder opt-in (D4)"
        );
    }

    #[test]
    fn the_account_folder_is_set_only_when_chosen_and_no_key_ever() {
        let e = env(None);
        assert!(!e.iter().any(|(k, _)| k == "CLAUDE_CONFIG_DIR"));
        let e = env(Some(Path::new("/d/ai-accounts/claude/2")));
        assert!(
            e.iter()
                .any(|(k, v)| k == "CLAUDE_CONFIG_DIR" && v == "/d/ai-accounts/claude/2")
        );
        assert!(
            e.iter()
                .any(|(k, v)| k == "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC" && v == "1")
        );
        assert!(!e.iter().any(|(k, _)| {
            let k = k.to_string_lossy();
            k.contains("API_KEY") || k.contains("TOKEN")
        }));
    }

    #[test]
    fn status_and_login() {
        assert_eq!(status(), ["auth", "status", "--json"]);
        assert_eq!(login(false), ["auth", "login", "--claudeai"]);
        assert_eq!(login(true), ["auth", "login", "--console"]);
    }
}
