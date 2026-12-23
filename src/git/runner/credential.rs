//! `git credential`: what goes in and comes out is secret, so the log and the errors keep the
//! argument vector only (git's stderr is thrown away too: a helper may repeat what it was given).

use super::{GitError, Mode, Runner};

/// What git is asked to do with a saved login.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Credential {
    /// Answer with the saved one, never asking the user.
    Fill,
    /// Hand it to the credential helper to keep.
    Approve,
    /// Have the helper forget it.
    Reject,
}

impl Credential {
    fn word(self) -> &'static str {
        match self {
            Credential::Fill => "fill",
            Credential::Approve => "approve",
            Credential::Reject => "reject",
        }
    }
}

impl Runner {
    /// Runs one `git credential` step with its description (`protocol=...`) on standard input.
    pub async fn credential(&self, step: Credential, input: &[u8]) -> Result<Vec<u8>, GitError> {
        let mode = match step {
            Credential::Fill => Mode::Background,
            Credential::Approve | Credential::Reject => Mode::User,
        };
        let args = [
            "-c",
            "core.askPass=",
            "-c",
            "credential.interactive=false",
            "credential",
            step.word(),
        ];
        self.run_inner_async(args, mode, Some(input), &[0], true)
            .await
    }

    /// The same runner with every way a credential helper could open a window or ask in a
    /// terminal turned off.
    pub fn never_asking(&self) -> Runner {
        let mut r = self.clone();
        for (name, value) in [
            ("GCM_INTERACTIVE", "Never"),
            ("GIT_ASKPASS", ""),
            ("SSH_ASKPASS", ""),
            ("GIT_TERMINAL_PROMPT", "0"),
        ] {
            r.env.push((name.into(), value.into()));
        }
        r
    }
}
