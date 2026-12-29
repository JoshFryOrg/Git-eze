//! Argument vectors and environment for `codex`, pure. Every switch was checked against codex-cli
//! 0.180.0 on 2026-12-29 by reading the request it makes (`rulebook/network-and-privacy.md`, "Codex").

use std::ffi::OsString;
use std::path::Path;

/// Replaces Codex's own agent instructions. The task's instructions travel on stdin with the data.
pub const INSTRUCTIONS: &str = "You are a careful assistant inside a desktop Git client. The input holds \
your task's instructions followed by the data. Do not use tools. Give one final answer in the required \
JSON form, in the language of the data's text, and never ask questions.";

/// What Codex can do on its own, each turned off. Codex refuses to start on a name it does not
/// know, so one that is renamed stops the call instead of quietly coming back.
const FEATURES_OFF: [&str; 13] = [
    // Without its host every tool call fails, whatever is offered.
    "code_mode_host",
    // Commands: the one way it reads files.
    "shell_tool",
    "unified_exec",
    "view_image",
    "apps",
    "plugins",
    "hooks",
    "multi_agent",
    "goals",
    "image_generation",
    "browser_use",
    "computer_use",
    "memories",
];

/// Settings of the call. A value that is not TOML is taken as text, so paths need no quotes.
const CONFIG: [&str; 9] = [
    "web_search=disabled",
    "approval_policy=never",
    // No AGENTS.md of a folder, no list of the user's skills, nothing about this computer.
    "project_doc_max_bytes=0",
    "skills.include_instructions=false",
    "skills.bundled.enabled=false",
    "include_permissions_instructions=false",
    "include_environment_context=false",
    "analytics.enabled=false",
    "history.persistence=none",
];

/// What varies between calls.
#[derive(Clone, Copy, Debug)]
pub struct CallOptions<'a> {
    /// The file holding the answer's JSON Schema.
    pub schema: &'a Path,
    /// The file holding [`INSTRUCTIONS`].
    pub instructions: &'a Path,
    pub model: Option<&'a str>,
    pub effort: Option<&'a str>,
}

/// `codex exec ... -` for one request. Input goes on stdin.
pub fn call(o: &CallOptions) -> Vec<OsString> {
    let mut a: Vec<OsString> = [
        "exec",
        "--json",
        "--color",
        "never",
        // Nothing kept, and none of the user's or a repository's settings, servers or rules.
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--strict-config",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
        "--no-subagents",
    ]
    .map(OsString::from)
    .to_vec();
    for f in FEATURES_OFF {
        a.extend(["--disable".into(), f.into()]);
    }
    for c in CONFIG {
        a.extend(["-c".into(), c.into()]);
    }
    let mut file = OsString::from("model_instructions_file=");
    file.push(o.instructions);
    a.extend(["-c".into(), file]);
    a.extend(["--output-schema".into(), o.schema.into()]);
    for (flag, value) in [("--model", o.model), ("--effort", o.effort)] {
        if let Some(v) = value {
            a.extend([flag.into(), v.into()]);
        }
    }
    a.push("-".into());
    a
}

/// `codex login status`: exits 0 when signed in, 1 when not. Its words go to stderr and can hold
/// part of an API key, so only the exit code is read.
pub fn status() -> [&'static str; 2] {
    ["login", "status"]
}

/// The account folder when the profile has one. Never a key or token.
pub fn env(account_dir: Option<&Path>) -> Vec<(OsString, OsString)> {
    account_dir
        .map(|d| (OsString::from("CODEX_HOME"), d.as_os_str().to_owned()))
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(model: Option<&str>) -> Vec<String> {
        call(&CallOptions {
            schema: Path::new("/d/s.json"),
            instructions: Path::new("/d/i.md"),
            model,
            effort: None,
        })
        .into_iter()
        .map(|a| a.into_string().unwrap())
        .collect()
    }

    fn has(a: &[String], flag: &str, value: &str) -> bool {
        a.windows(2).any(|w| w[0] == flag && w[1] == value)
    }

    #[test]
    fn a_call_can_run_nothing_and_keeps_nothing() {
        let a = args(None);
        assert_eq!((a[0].as_str(), a.last().unwrap().as_str()), ("exec", "-"));
        for f in ["code_mode_host", "shell_tool", "unified_exec", "hooks"] {
            assert!(has(&a, "--disable", f), "{f}");
        }
        assert!(has(&a, "--sandbox", "read-only"));
        assert!(has(&a, "-c", "approval_policy=never"));
        assert!(has(&a, "-c", "web_search=disabled"));
        assert!(has(&a, "-c", "model_instructions_file=/d/i.md"));
        assert!(has(&a, "--output-schema", "/d/s.json"));
        for f in [
            "--ephemeral",
            "--ignore-user-config",
            "--ignore-rules",
            "--strict-config",
            "--no-subagents",
        ] {
            assert!(a.iter().any(|x| x == f), "{f}");
        }
        assert!(!a.iter().any(|x| x == "--model" || x == "--trust"));
        assert!(has(&args(Some("m")), "--model", "m"));
    }

    #[test]
    fn the_account_folder_only_when_chosen() {
        assert!(env(None).is_empty());
        let e = env(Some(Path::new("/d/2")));
        assert_eq!(e, [("CODEX_HOME".into(), "/d/2".into())]);
    }
}
