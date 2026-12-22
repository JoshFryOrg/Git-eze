//! The "Sign in to GitHub" dialog's pure parts (phase 18b, the simplicity plan's S1): which
//! screen comes next, the permissions a repository needs worked out from what it uses, the
//! one-line summary of them, the one-time code in gh's browser sign-in, and the one problem (with
//! its single fix) the status check found. The UI is `ui/tab/signin_dialog.rs`.

use super::permissions::{self, Access, Feature, Permission};
use super::token_login::Finding;

/// The way the user chose to sign in on the first screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// Paste a fine-grained token (the default: maintainer, 2026-12-15, plan D2).
    #[default]
    Token,
    /// gh's browser sign-in with a one-time code.
    Browser,
    /// A name and password, kept by the user's git (`git::saved_login`).
    Password,
}

/// One screen of the dialog.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// gh is not installed: install it, then check again.
    NeedGh,
    /// Paste a token, or sign in with the browser.
    #[default]
    Choose,
    /// The token page link, the permissions summary and the masked field.
    Token,
    /// The permission checklist and presets, behind "Change…".
    Permissions,
    /// Waiting for gh's browser sign-in.
    Browser,
    /// The name with a password or token that git keeps.
    GitLogin,
    /// Signed in.
    Done,
}

impl Screen {
    /// The first screen: the choice, or the install screen when gh is missing.
    pub fn first(gh_found: bool) -> Screen {
        if gh_found {
            Screen::Choose
        } else {
            Screen::NeedGh
        }
    }

    /// Where Next (Enter) goes from here; `None` where Next is not a move to another screen
    /// (the token screen signs in, the browser screen waits, Done closes).
    pub fn next(self, way: Way) -> Option<Screen> {
        match (self, way) {
            (Screen::Choose, Way::Token) => Some(Screen::Token),
            (Screen::Choose, Way::Browser) => Some(Screen::Browser),
            (Screen::Choose, Way::Password) => Some(Screen::GitLogin),
            (Screen::Permissions, _) => Some(Screen::Token),
            _ => None,
        }
    }

    /// Where Back goes; `None` on a first screen and on Done.
    pub fn back(self) -> Option<Screen> {
        match self {
            Screen::Token | Screen::Browser | Screen::GitLogin => Some(Screen::Choose),
            Screen::Permissions => Some(Screen::Token),
            Screen::NeedGh | Screen::Choose | Screen::Done => None,
        }
    }
}

/// What the token needs for this repository, worked out from what it uses: a GitHub remote means
/// pushing and pull requests (Contents and Pull requests, read and write); otherwise pushing only.
pub fn suggested_features(has_github_remote: bool) -> Vec<Feature> {
    if has_github_remote {
        vec![
            Feature::Browse,
            Feature::Push,
            Feature::ViewPulls,
            Feature::WritePulls,
        ]
    } else {
        vec![Feature::Browse, Feature::Push]
    }
}

/// The permissions for `features` grouped by access, Metadata left out (GitHub always adds it):
/// `[("Contents, Pull requests", ReadWrite), ("Actions, Commit statuses", Read)]`, widest first.
pub fn summary(features: &[Feature]) -> Vec<(String, Access)> {
    let set = permissions::minimum(features);
    let names = |access: Access| {
        set.iter()
            .filter(|(p, a)| *p != Permission::Metadata && *a == access)
            .map(|(p, _)| p.name())
            .collect::<Vec<_>>()
            .join(", ")
    };
    [Access::ReadWrite, Access::Read]
        .into_iter()
        .map(|a| (names(a), a))
        .filter(|(n, _)| !n.is_empty())
        .collect()
}

/// The one-time code and the page to enter it on, from what `gh auth login --web` has written
/// so far. Run without a terminal, gh prints "! First copy your one-time code: ABCD-1234" and
/// "Open this URL to continue in your web browser: https://github.com/login/device" and waits
/// (cli/cli `internal/authflow/flow.go`, checked 2026-12-15).
pub fn device_prompt(text: &str) -> (Option<String>, Option<String>) {
    let mut code = None;
    let mut url = None;
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(at) = lower.find("one-time code")
            && let Some(rest) = line.get(at + "one-time code".len()..)
            && let Some(c) = rest
                .split(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '-'))
                .find(|w| w.len() >= 8 && w.contains('-'))
        {
            code = Some(c.to_string());
        }
        if let Some(i) = line.find("https://") {
            let u = line[i..].split_whitespace().next().unwrap_or_default();
            url = Some(u.to_string());
        }
    }
    (code, url)
}

/// The one problem the status check found after signing in, worst first, with its single fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The token is kept in a plain file: fix by signing in again (gh then uses the keyring).
    PlainText,
    /// gh is signed in as another account: fix by using that account here.
    OtherAccount(String),
    /// Nothing signed in, or gh reported an error: fix by signing in again.
    NotSignedIn,
    /// A token in the environment wins over the stored one; no button fixes that.
    Environment(String),
}

/// The problem to show for the check's findings, if any.
pub fn problem(found: &[Finding]) -> Option<Problem> {
    let rank = |f: &Finding| match f {
        Finding::NotSignedIn | Finding::Error(_) => 0,
        Finding::UnexpectedAccount { .. } => 1,
        Finding::PlainText(_) => 2,
        Finding::FromEnvironment(_) => 3,
    };
    let worst = found.iter().min_by_key(|f| rank(f))?;
    Some(match worst {
        Finding::NotSignedIn | Finding::Error(_) => Problem::NotSignedIn,
        Finding::UnexpectedAccount { found, .. } => Problem::OtherAccount(found.clone()),
        Finding::PlainText(_) => Problem::PlainText,
        Finding::FromEnvironment(n) => Problem::Environment(n.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screens_move_forward_and_back() {
        assert_eq!(Screen::first(true), Screen::Choose);
        assert_eq!(Screen::first(false), Screen::NeedGh);
        assert_eq!(Screen::Choose.next(Way::Token), Some(Screen::Token));
        assert_eq!(Screen::Choose.next(Way::Browser), Some(Screen::Browser));
        assert_eq!(Screen::Token.next(Way::Token), None);
        assert_eq!(Screen::Permissions.next(Way::Token), Some(Screen::Token));
        assert_eq!(Screen::Token.back(), Some(Screen::Choose));
        assert_eq!(Screen::Permissions.back(), Some(Screen::Token));
        assert_eq!(Screen::Browser.back(), Some(Screen::Choose));
        assert_eq!(Screen::Choose.back(), None);
        assert_eq!(Screen::Done.back(), None);
        assert_eq!(Way::default(), Way::Token);
    }

    #[test]
    fn a_github_remote_needs_contents_and_pull_requests_read_and_write() {
        let s = summary(&suggested_features(true));
        assert_eq!(
            s,
            vec![("Contents, Pull requests".into(), Access::ReadWrite)]
        );
        let s = summary(&suggested_features(false));
        assert_eq!(s, vec![("Contents".into(), Access::ReadWrite)]);
        let s = summary(&permissions::READ_WRITE);
        assert_eq!(
            s,
            vec![
                ("Contents, Pull requests".into(), Access::ReadWrite),
                ("Actions, Commit statuses".into(), Access::Read),
            ]
        );
        assert!(summary(&[]).is_empty());
    }

    #[test]
    fn the_device_code_and_page_are_read_from_gh() {
        let out = "! First copy your one-time code: AB12-CD34\n\
                   Open this URL to continue in your web browser: https://github.com/login/device\n";
        let (code, url) = device_prompt(out);
        assert_eq!(code.as_deref(), Some("AB12-CD34"));
        assert_eq!(url.as_deref(), Some("https://github.com/login/device"));
        assert_eq!(device_prompt(""), (None, None));
        let (code, _) = device_prompt("! One-time code (AB12-CD34) copied to clipboard");
        assert_eq!(code.as_deref(), Some("AB12-CD34"));
    }

    #[test]
    fn the_worst_finding_is_the_one_problem() {
        assert_eq!(problem(&[]), None);
        let f = vec![
            Finding::PlainText("/x/hosts.yml".into()),
            Finding::UnexpectedAccount {
                expected: "a".into(),
                found: "b".into(),
            },
        ];
        assert_eq!(problem(&f), Some(Problem::OtherAccount("b".into())));
        assert_eq!(
            problem(&[Finding::PlainText("p".into())]),
            Some(Problem::PlainText)
        );
        assert_eq!(
            problem(&[Finding::Error("x".into()), Finding::PlainText("p".into())]),
            Some(Problem::NotSignedIn)
        );
        assert_eq!(
            problem(&[Finding::FromEnvironment("GH_TOKEN".into())]),
            Some(Problem::Environment("GH_TOKEN".into()))
        );
    }
}
