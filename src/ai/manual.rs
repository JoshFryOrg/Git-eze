//! The "Do it yourself" commands (maintainer's request, 2026-12-15): how to make a Claude account
//! folder, point `claude` at it and sign in, for each shell. One pure function builds them, so
//! the panel (behind Details) and `docs/ai-accounts.md` cannot drift (a test compares them).

use std::path::Path;

/// A shell the steps are written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    PowerShell,
    Cmd,
    Bash,
    Zsh,
}

impl Shell {
    pub fn label(self) -> &'static str {
        match self {
            Shell::PowerShell => "PowerShell",
            Shell::Cmd => "Command Prompt",
            Shell::Bash => "bash",
            Shell::Zsh => "zsh",
        }
    }

    /// The shells shown on this OS, the usual one first.
    pub fn for_this_os() -> [Shell; 2] {
        match std::env::consts::OS {
            "windows" => [Shell::PowerShell, Shell::Cmd],
            "macos" => [Shell::Zsh, Shell::Bash],
            _ => [Shell::Bash, Shell::Zsh],
        }
    }
}

/// What a step does; the UI words for each are in `ui::strings`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    CreateFolder,
    PointClaude,
    SignIn,
    Check,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub kind: StepKind,
    pub command: String,
}

/// `folder` as one word for `shell`.
fn quote(shell: Shell, folder: &Path) -> String {
    let f = folder.display().to_string();
    match shell {
        // Single quotes: nothing inside expands; a ' is doubled.
        Shell::PowerShell => format!("'{}'", f.replace('\'', "''")),
        // A Windows path cannot hold a double quote.
        Shell::Cmd => format!("\"{f}\""),
        Shell::Bash | Shell::Zsh => format!("'{}'", f.replace('\'', "'\\''")),
    }
}

/// The four steps for `shell` and the account folder `folder`.
pub fn steps(shell: Shell, folder: &Path) -> Vec<Step> {
    let q = quote(shell, folder);
    let (mk, point) = match shell {
        Shell::PowerShell => (
            format!("New-Item -ItemType Directory -Force {q}"),
            format!("$env:CLAUDE_CONFIG_DIR = {q}"),
        ),
        Shell::Cmd => (
            format!("mkdir {q}"),
            format!("set \"CLAUDE_CONFIG_DIR={}\"", folder.display()),
        ),
        Shell::Bash | Shell::Zsh => (
            format!("mkdir -p {q}"),
            format!("export CLAUDE_CONFIG_DIR={q}"),
        ),
    };
    vec![
        Step {
            kind: StepKind::CreateFolder,
            command: mk,
        },
        Step {
            kind: StepKind::PointClaude,
            command: point,
        },
        Step {
            kind: StepKind::SignIn,
            command: "claude auth login --claudeai".into(),
        },
        Step {
            kind: StepKind::Check,
            command: "claude auth status".into(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIN: &str = r"C:\Users\you\AppData\Local\Git-eze\ai-accounts\claude\2";
    const NIX: &str = "/home/you/.local/share/Git-eze/ai-accounts/claude/2";

    fn cmds(shell: Shell, f: &str) -> Vec<String> {
        steps(shell, Path::new(f))
            .into_iter()
            .map(|s| s.command)
            .collect()
    }

    #[test]
    fn powershell() {
        assert_eq!(
            cmds(Shell::PowerShell, r"C:\Users\A B\it's"),
            [
                r"New-Item -ItemType Directory -Force 'C:\Users\A B\it''s'",
                r"$env:CLAUDE_CONFIG_DIR = 'C:\Users\A B\it''s'",
                "claude auth login --claudeai",
                "claude auth status",
            ]
        );
    }

    #[test]
    fn cmd() {
        assert_eq!(
            cmds(Shell::Cmd, r"C:\Users\A B\x")[..2],
            [
                r#"mkdir "C:\Users\A B\x""#,
                r#"set "CLAUDE_CONFIG_DIR=C:\Users\A B\x""#
            ]
        );
    }

    #[test]
    fn bash_and_zsh() {
        for sh in [Shell::Bash, Shell::Zsh] {
            assert_eq!(
                cmds(sh, "/home/a b/it's")[..2],
                [
                    r"mkdir -p '/home/a b/it'\''s'",
                    r"export CLAUDE_CONFIG_DIR='/home/a b/it'\''s'"
                ]
            );
        }
    }

    #[test]
    fn the_docs_page_shows_exactly_these_commands() {
        let doc = include_str!("../../docs/ai-accounts.md");
        for (shell, folder) in [
            (Shell::PowerShell, WIN),
            (Shell::Cmd, WIN),
            (Shell::Bash, NIX),
            (Shell::Zsh, NIX),
        ] {
            for c in cmds(shell, folder) {
                assert!(
                    doc.contains(&c),
                    "docs/ai-accounts.md lacks `{c}` for {shell:?}"
                );
            }
        }
    }

    #[test]
    fn the_add_account_folder_is_the_one_the_steps_use() {
        let t = tempfile::tempdir().unwrap();
        let dir = crate::ai::accounts::next_dir(t.path(), crate::ai::ProviderKind::Claude);
        let s = steps(Shell::Bash, &dir);
        assert!(s[0].command.contains(&dir.display().to_string()));
    }
}
