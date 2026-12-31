//! Recognises the git failures a user meets most often from git's stderr, so the UI can say each
//! in one plain sentence (`ui::tab::branches::error_text`) and keep git's own text in the
//! command log. Pure; anything not recognised returns `None` and git's text is shown as before.

/// A git failure the app can explain in plain words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The repository has no remote to push to or fetch from.
    NoRemote,
    /// The branch is not on the server (it syncs with nothing, or with a branch that is not
    /// there), so there is nothing to pull.
    NotOnServer,
    /// Git refused a plain push: the branch syncs with one of a different name.
    OtherName,
    /// The remote has commits this branch lacks (a push was refused as not a fast-forward).
    Behind,
    /// A force push with lease found the remote branch moved since the last fetch.
    StaleLease,
    /// The remote refused the login, or git could not ask for one.
    SignIn,
    /// An SSH key was refused.
    SshKey,
    /// The remote repository does not exist, or this login cannot see it.
    NotFound,
    /// The server could not be reached.
    Offline,
    /// A remote with that name already exists.
    RemoteExists,
    /// Nothing to push: the branch has no commit yet.
    NoCommits,
    /// Uncommitted changes would be overwritten by the switch, pull or merge.
    LocalChanges,
    /// Another git process holds the repository's lock.
    Locked,
}

/// Whether `text` (git's words, or a provider program's) says the server could not be reached.
pub fn is_offline(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    [
        "could not resolve host",
        "failed to connect",
        "could not connect to server",
        "connection timed out",
        "connection was reset",
        "network is unreachable",
        "no route to host",
        // gh and the other providers' programs, by way of Go's network code.
        "error connecting to",
        "dial tcp",
        "no such host",
        "i/o timeout",
        "tls handshake timeout",
    ]
    .iter()
    .any(|s| text.contains(s))
}

/// Which [`Problem`] git's `stderr` describes, if any.
pub fn classify(stderr: &str) -> Option<Problem> {
    let e = stderr.to_ascii_lowercase();
    let has = |s: &str| e.contains(s);
    Some(if has("stale info") {
        Problem::StaleLease
    } else if has("[rejected]") && (has("fetch first") || has("non-fast-forward")) {
        Problem::Behind
    } else if has("no tracking information for the current branch")
        || has("but no such ref was fetched")
    {
        Problem::NotOnServer
    } else if has("does not match\nthe name of your current branch") {
        Problem::OtherName
    } else if has("no configured push destination")
        || has("has no remote")
        || has("no remote repository specified")
    {
        Problem::NoRemote
    } else if has("permission denied (publickey") || has("host key verification failed") {
        Problem::SshKey
    } else if has("authentication failed")
        || has("could not read username")
        || has("could not read password")
        || has("terminal prompts disabled")
        || has("invalid username or password")
    {
        Problem::SignIn
    } else if has("repository not found")
        || has("does not appear to be a git repository")
        || (has("repository '") && has("' not found"))
    {
        Problem::NotFound
    } else if is_offline(stderr) {
        Problem::Offline
    } else if has("remote") && has("already exists") {
        Problem::RemoteExists
    } else if has("src refspec") && has("does not match any") {
        Problem::NoCommits
    } else if has("would be overwritten by") {
        Problem::LocalChanges
    } else if has("index.lock") && has("file exists") {
        Problem::Locked
    } else {
        return None;
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_git_s_common_failures() {
        let cases = [
            (
                "To https://github.com/o/r.git\n ! [rejected]        main -> main (fetch first)\nerror: failed to push some refs",
                Problem::Behind,
            ),
            (
                " ! [rejected]        main -> main (non-fast-forward)",
                Problem::Behind,
            ),
            (
                " ! [rejected]        main -> main (stale info)",
                Problem::StaleLease,
            ),
            (
                "fatal: No configured push destination.\nEither specify the URL",
                Problem::NoRemote,
            ),
            ("this repository has no remote", Problem::NoRemote),
            (
                "There is no tracking information for the current branch.\nPlease specify which",
                Problem::NotOnServer,
            ),
            (
                "git@github.com: Permission denied (publickey).\nfatal: Could not read from remote repository.",
                Problem::SshKey,
            ),
            (
                "remote: Invalid username or password.\nfatal: Authentication failed for 'https://github.com/o/r.git/'",
                Problem::SignIn,
            ),
            (
                "fatal: could not read Username for 'https://github.com': terminal prompts disabled",
                Problem::SignIn,
            ),
            (
                "remote: Repository not found.\nfatal: repository 'https://github.com/o/x.git/' not found",
                Problem::NotFound,
            ),
            (
                "fatal: 'nowhere' does not appear to be a git repository",
                Problem::NotFound,
            ),
            (
                "fatal: unable to access 'https://x/': Could not resolve host: x",
                Problem::Offline,
            ),
            (
                "error: remote origin already exists.",
                Problem::RemoteExists,
            ),
            (
                "error: src refspec main does not match any",
                Problem::NoCommits,
            ),
            (
                "error: Your local changes to the following files would be overwritten by checkout:",
                Problem::LocalChanges,
            ),
            (
                "fatal: Unable to create '/r/.git/index.lock': File exists.",
                Problem::Locked,
            ),
        ];
        for (stderr, want) in cases {
            assert_eq!(classify(stderr), Some(want), "{stderr}");
        }
    }

    #[test]
    fn leaves_the_rest_alone() {
        for stderr in [
            "",
            "error: failed to push some refs to 'origin'",
            "Unable to push locked files",
            "hook said no",
            "CONFLICT (content): Merge conflict in f",
        ] {
            assert_eq!(classify(stderr), None, "{stderr}");
        }
    }
}
