//! `git-eze-cli issue`: list, view and change issues through the same calls the app makes.

use super::*;

pub async fn issue(cmd: &IssueCmd, cx: &Context) -> Result<Outcome, CliError> {
    let (gh, login, _) = open_forge(cx).await?;
    if let IssueCmd::List { closed, mine } = cmd {
        return issue_list_with(gh.as_ref(), *closed, *mine, &login).await;
    }
    issue_with(cmd, gh.as_ref(), cx.dry_run).await
}

/// The Issues section's list with its filter (the same `filter_issues` the app uses).
async fn issue_list_with(
    gh: &dyn Forge,
    closed: bool,
    mine: bool,
    login: &str,
) -> Result<Outcome, CliError> {
    use crate::app::github_state::{IssueFilter, filter_issues};
    let filter = if closed {
        IssueFilter::Closed
    } else if mine {
        IssueFilter::Mine
    } else {
        IssueFilter::Open
    };
    let (open, gone) = if closed {
        (Vec::new(), gh.closed_issues().await.map_err(gh_err)?)
    } else {
        (gh.issues().await.map_err(gh_err)?, Vec::new())
    };
    let issues = filter_issues(&open, &gone, login, filter);
    let human = issues
        .iter()
        .map(|i| format!("#{} {}", i.number, i.title))
        .collect::<Vec<_>>()
        .join("\n");
    Ok(Outcome::new(
        json!({"issues": issues.iter().map(|i| issue_row(i)).collect::<Vec<_>>()}),
        human,
    ))
}

fn issue_row(i: &crate::forge::Issue) -> Value {
    json!({"number": i.number, "title": i.title, "author": i.author.login,
        "labels": i.labels.clone(),
        "assignees": i.assignees.iter().map(|a| a.login.clone()).collect::<Vec<_>>(),
        "url": i.url, "updated_at": i.updated_at})
}

/// Refused in plain terms when the provider does not open issues in Git-eze.
fn needs_issue_view(gh: &dyn Forge) -> Result<(), CliError> {
    if gh.capabilities().issue_view {
        Ok(())
    } else {
        Err(CliError::new(
            exit::PRECONDITION,
            "unsupported",
            "this provider does not offer issue changes from Git-eze",
        ))
    }
}

pub(super) async fn issue_with(
    cmd: &IssueCmd,
    gh: &dyn Forge,
    dry_run: bool,
) -> Result<Outcome, CliError> {
    let row = issue_row;
    match cmd {
        IssueCmd::List { closed, mine } => issue_list_with(gh, *closed, *mine, "").await,
        IssueCmd::View { number } if gh.capabilities().issue_view => {
            let i = gh.issue(*number).await.map_err(gh_err)?;
            let mut human = format!(
                "#{} {} [{}]\n{}\n\n{}",
                i.number, i.title, i.state, i.url, i.body
            );
            for c in &i.comments {
                human.push_str(&format!("\n\n{}: {}", c.author.login, c.body));
            }
            Ok(Outcome::new(
                json!({"number": i.number, "title": i.title, "author": i.author.login,
                    "labels": i.labels, "url": i.url, "updated_at": i.created_at,
                    "body": i.body, "state": i.state,
                    "assignees": i.assignees.iter().map(|a| a.login.clone()).collect::<Vec<_>>(),
                    "comments": i.comments.iter().map(timeline_row).collect::<Vec<_>>()}),
                human,
            ))
        }
        IssueCmd::View { number } => {
            let issues = gh.issues().await.map_err(gh_err)?;
            let i = issues.iter().find(|i| i.number == *number).ok_or_else(|| {
                CliError::new(
                    exit::NOT_FOUND,
                    "not_found",
                    format!("#{number} is not an open issue"),
                )
            })?;
            Ok(Outcome::new(
                row(i),
                format!("#{} {}\n{}", i.number, i.title, i.url),
            ))
        }
        IssueCmd::Comment {
            number,
            body,
            body_file,
        } => {
            needs_issue_view(gh)?;
            let text = text_arg(body, body_file, "the comment's text")?;
            gh.issue_comment(*number, &text).await.map_err(gh_err)?;
            Ok(Outcome::new(
                json!({"number": number, "dry_run": dry_run}),
                format!("commented on #{number}"),
            ))
        }
        IssueCmd::Labels {
            number,
            add,
            remove,
        } => {
            change_with(
                gh,
                Item::Issue(*number),
                Edits::Labels,
                add,
                remove,
                dry_run,
            )
            .await
        }
        IssueCmd::Assign {
            number,
            add,
            remove,
        } => {
            change_with(
                gh,
                Item::Issue(*number),
                Edits::Assignees,
                add,
                remove,
                dry_run,
            )
            .await
        }
        IssueCmd::EditComment {
            number,
            id,
            body,
            body_file,
        } => edit_comment_with(gh, Item::Issue(*number), id, body, body_file, dry_run).await,
        IssueCmd::Close { number } | IssueCmd::Reopen { number } => {
            needs_issue_view(gh)?;
            let open = matches!(cmd, IssueCmd::Reopen { .. });
            gh.set_issue_state(*number, open).await.map_err(gh_err)?;
            let state = if open {
                crate::forge::state::OPEN
            } else {
                crate::forge::state::CLOSED
            };
            Ok(Outcome::new(
                json!({"number": number, "state": state, "dry_run": dry_run}),
                format!("#{number} is {}", state.to_lowercase()),
            ))
        }
        IssueCmd::Create {
            title,
            body,
            body_file,
        } => {
            needs_issue_view(gh)?;
            if title.trim().is_empty() {
                return Err(CliError::new(exit::USAGE, "usage", "the title is empty"));
            }
            let body = if body.is_none() && body_file.is_none() {
                String::new()
            } else {
                text_arg(body, body_file, "the description")?
            };
            let url = gh
                .create_issue(&crate::forge::NewIssue {
                    title: title.clone(),
                    body,
                })
                .await
                .map_err(gh_err)?;
            Ok(Outcome::new(json!({"url": url, "dry_run": dry_run}), url))
        }
    }
}
