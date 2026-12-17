//! Notifications (N3b): a review asked of you, a check that failed on your change request, your
//! change request merged. Found by comparing two reads of the open change requests (the read the
//! app already makes through `Forge`), so no provider needs a notification feed. Polled every
//! [`POLL`] while the app is open and when a window gains focus (plan D3), paused by the rate
//! limit like every other read. Pure, apart from [`show_os`].

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::forge::{ChangeRequest, CheckState};
use crate::git::{CommandLog, Mode, Runner};

/// How often the change requests are read for notifications when no window is focused (D3).
pub const POLL: Duration = Duration::from_secs(5 * 60);
/// A window gaining focus reads again only when the last read is older than this.
pub const ON_FOCUS: Duration = Duration::from_secs(30);
/// The most notifications kept per repository; older ones drop off.
pub const KEEP: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    ReviewRequested,
    CheckFailed,
    Merged,
}

impl NoticeKind {
    pub fn key(self) -> &'static str {
        match self {
            NoticeKind::ReviewRequested => "review_requested",
            NoticeKind::CheckFailed => "check_failed",
            NoticeKind::Merged => "merged",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub read: bool,
}

impl Notice {
    pub fn new(kind: NoticeKind, p: &ChangeRequest) -> Self {
        Self {
            kind,
            number: p.number,
            title: p.title.clone(),
            url: p.url.clone(),
            read: false,
        }
    }
}

fn mine(p: &ChangeRequest, login: &str) -> bool {
    !login.is_empty() && p.author.login.eq_ignore_ascii_case(login)
}

/// What changed between two reads for `login`: newly asked reviews, and own change requests
/// whose checks newly failed. The first read (`before` is `None`) says nothing, so opening the
/// app never floods the bell. Also returns the own change requests that left the open list:
/// the caller asks the provider whether each was merged ([`merged`]).
pub fn changes(
    before: Option<&[ChangeRequest]>,
    now: &[ChangeRequest],
    login: &str,
) -> (Vec<Notice>, Vec<u64>) {
    let Some(before) = before else {
        return (Vec::new(), Vec::new());
    };
    let was = |n: u64| before.iter().find(|p| p.number == n);
    let mut out = Vec::new();
    for p in now {
        let old = was(p.number);
        if p.wants_review_from(login) && !old.is_some_and(|o| o.wants_review_from(login)) {
            out.push(Notice::new(NoticeKind::ReviewRequested, p));
        }
        if mine(p, login)
            && p.checks() == CheckState::Fail
            && old.is_some_and(|o| o.checks() != CheckState::Fail)
        {
            out.push(Notice::new(NoticeKind::CheckFailed, p));
        }
    }
    let gone = before
        .iter()
        .filter(|o| mine(o, login) && !now.iter().any(|p| p.number == o.number))
        .map(|o| o.number)
        .collect();
    (out, gone)
}

/// A merged notice for a change request that left the open list, when the provider says it
/// was merged (`state` from its full view); a closed one says nothing.
pub fn merged(p: &ChangeRequest, state: &str) -> Option<Notice> {
    (state == crate::forge::state::MERGED).then(|| Notice::new(NoticeKind::Merged, p))
}

/// What needs `login` now, from one read (the command line has no earlier read to compare
/// with): reviews asked of them, and their change requests whose checks fail.
pub fn needs_you(now: &[ChangeRequest], login: &str) -> Vec<Notice> {
    let mut out = Vec::new();
    for p in now {
        if p.wants_review_from(login) {
            out.push(Notice::new(NoticeKind::ReviewRequested, p));
        }
        if mine(p, login) && p.checks() == CheckState::Fail {
            out.push(Notice::new(NoticeKind::CheckFailed, p));
        }
    }
    out
}

/// Adds `new` to `list`, newest first, at most [`KEEP`].
pub fn add(list: &mut Vec<Notice>, new: Vec<Notice>) {
    for n in new.into_iter().rev() {
        list.insert(0, n);
    }
    list.truncate(KEEP);
}

pub fn unread(list: &[Notice]) -> usize {
    list.iter().filter(|n| !n.read).count()
}

/// A program, its arguments and extra environment values.
pub type OsCommand = (PathBuf, Vec<String>, Vec<(String, String)>);

/// The program and arguments that show an OS notification here, the texts passed as arguments
/// or environment values (never inside a script). `None` where there is no known way.
pub fn os_command(title: &str, body: &str) -> Option<OsCommand> {
    if cfg!(windows) {
        const SCRIPT: &str = "$m=[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType=WindowsRuntime];\
            $t=$m::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02);\
            $x=$t.GetElementsByTagName('text');\
            [void]$x.Item(0).AppendChild($t.CreateTextNode($env:GIT_EZE_NOTE_TITLE));\
            [void]$x.Item(1).AppendChild($t.CreateTextNode($env:GIT_EZE_NOTE_BODY));\
            $m::CreateToastNotifier('Git-eze').Show([Windows.UI.Notifications.ToastNotification]::new($t))";
        Some((
            "powershell".into(),
            vec![
                "-NoProfile".into(),
                "-NonInteractive".into(),
                "-Command".into(),
                SCRIPT.into(),
            ],
            vec![
                ("GIT_EZE_NOTE_TITLE".into(), title.into()),
                ("GIT_EZE_NOTE_BODY".into(), body.into()),
            ],
        ))
    } else if cfg!(target_os = "macos") {
        Some((
            "osascript".into(),
            vec![
                "-e".into(),
                "on run argv".into(),
                "-e".into(),
                "display notification (item 2 of argv) with title (item 1 of argv)".into(),
                "-e".into(),
                "end run".into(),
                title.into(),
                body.into(),
            ],
            Vec::new(),
        ))
    } else {
        Some((
            "notify-send".into(),
            vec![
                "--app-name=Git-eze".into(),
                "--".into(),
                title.into(),
                body.into(),
            ],
            Vec::new(),
        ))
    }
}

/// Shows an OS notification (the setting `os_notifications`, off by default), logged like every
/// command; a failure is ignored (the bell still has it).
pub async fn show_os(dir: &Path, log: &CommandLog, title: &str, body: &str) {
    let Some((program, args, env)) = os_command(title, body) else {
        return;
    };
    let mut r = Runner::new(program, dir, log.clone());
    for (k, v) in env {
        r.env.push((k.into(), v.into()));
    }
    let _ = r.run_async(args, Mode::Background).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forge::{ForgeUser, Reviewer};

    fn cr(n: u64, author: &str, reviewer: &str, checks: CheckState) -> ChangeRequest {
        ChangeRequest {
            number: n,
            title: format!("t{n}"),
            author: ForgeUser::new(author),
            review_requests: if reviewer.is_empty() {
                Vec::new()
            } else {
                vec![Reviewer {
                    login: reviewer.into(),
                    team: String::new(),
                }]
            },
            checks_state: checks,
            ..Default::default()
        }
    }

    #[test]
    fn the_first_read_says_nothing() {
        let now = vec![cr(1, "x", "me", CheckState::Fail)];
        assert_eq!(changes(None, &now, "me"), (Vec::new(), Vec::new()));
    }

    #[test]
    fn a_new_review_request_a_new_failure_on_mine_and_mine_leaving_are_found() {
        let before = vec![
            cr(1, "x", "", CheckState::Pass),
            cr(2, "me", "", CheckState::Pending),
            cr(3, "me", "", CheckState::Pass),
            cr(4, "x", "", CheckState::Pending),
            cr(5, "x", "me", CheckState::None),
        ];
        let now = vec![
            cr(1, "x", "me", CheckState::Pass),
            cr(2, "me", "", CheckState::Fail),
            cr(4, "x", "", CheckState::Fail),
            cr(5, "x", "me", CheckState::None),
        ];
        let (notes, gone) = changes(Some(&before), &now, "ME");
        let got: Vec<(NoticeKind, u64)> = notes.iter().map(|n| (n.kind, n.number)).collect();
        assert_eq!(
            got,
            vec![
                (NoticeKind::ReviewRequested, 1),
                (NoticeKind::CheckFailed, 2)
            ]
        );
        assert_eq!(gone, vec![3]);
        assert!(merged(&before[2], "MERGED").is_some());
        assert!(merged(&before[2], "CLOSED").is_none());
    }

    #[test]
    fn one_read_lists_what_needs_you_now() {
        let now = vec![
            cr(1, "x", "me", CheckState::Pass),
            cr(2, "me", "", CheckState::Fail),
            cr(3, "x", "", CheckState::Fail),
        ];
        let got: Vec<u64> = needs_you(&now, "me").iter().map(|n| n.number).collect();
        assert_eq!(got, vec![1, 2]);
    }

    #[test]
    fn the_list_keeps_the_newest_first_and_counts_unread() {
        let mut list = Vec::new();
        let p = cr(1, "x", "", CheckState::None);
        add(&mut list, vec![Notice::new(NoticeKind::Merged, &p)]);
        let many: Vec<Notice> = (0..KEEP + 5)
            .map(|i| {
                Notice::new(
                    NoticeKind::ReviewRequested,
                    &cr(i as u64 + 10, "x", "", CheckState::None),
                )
            })
            .collect();
        add(&mut list, many);
        assert_eq!(list.len(), KEEP);
        assert_eq!(list[0].number, 10);
        list[0].read = true;
        assert_eq!(unread(&list), KEEP - 1);
    }

    #[test]
    fn os_texts_are_arguments_never_part_of_a_script() {
        let (_, args, env) = os_command("Title \"x\"", "Body'; rm -rf /").unwrap();
        let in_args = args.iter().any(|a| a == "Body'; rm -rf /");
        let in_env = env.iter().any(|(_, v)| v == "Body'; rm -rf /");
        assert!(in_args || in_env);
        assert!(
            args.iter()
                .all(|a| !a.contains("rm -rf") || a == "Body'; rm -rf /")
        );
    }
}
