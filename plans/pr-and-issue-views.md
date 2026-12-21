# Plan: pull request and issue views, rendered and usable on every provider (0.1.5)

Status: in progress on `next/0.1.4` (folded into 0.1.4 by the maintainer, 2026-12-18). Asked for by the maintainer, 2026-12-18.

## Goal

1. **Pull request view**: a header (state, author, branches, labels, reviewers, assignees, checks); the
   description as rendered Markdown (headings, tables, lists, code, links, checklists, details, @mentions,
   #refs); tabs Conversation, Commits, Files changed (the app's diff view with line comments), Checks; actions
   grouped by purpose, not one flat row.
2. **Issue view** in the app (today a click opens the browser): rendered body, comments, labels, assignees,
   state.
3. **Rendering faults fixed** in these views: long titles, overflow, contrast, spacing (`rulebook/ui.md`).
4. **Everyday actions on every provider**, each one typed `Forge` call the app and `git-eze-cli` share,
   hidden where the provider cannot do it: comment, reply, edit; approve, request changes; merge (allowed
   methods); close and reopen; draft; assign; labels; request reviewers; CI runs (list, log, re-run, cancel);
   create issues and pull requests.

## What is there now

- `src/ui/tab/github/views.rs` `render_pr` (one scroll column, a flat row of seven secondary buttons);
  state in `github.rs` (`PrView`), dialogs in `github/dialogs.rs`, line comments in `tab/review.rs`.
- The body goes through `forge::github::text::markdown_lite` (headings, bullets, code only), which is why
  tables print as `| a | b |` (maintainer's screenshot of #475).
- The file preview already renders Markdown with the kit's `text::TextView::markdown`
  (`ui/tab/file_preview.rs:387`), which handles GFM tables, task lists, an HTML subset (details, summary,
  img), link clicks, image sources and custom inline parsers. **No second renderer is needed; `markdown_lite`
  goes.**
- `Forge::issues()` has no body, state or assignees, and no single-issue read.
- `Capabilities` (`forge/capabilities.rs`) has no flags for labels, assignees, reviewer requests,
  close/reopen, edit comments, run logs or cancel.

## Phases

Each phase keeps the gates green, puts words in `strings.rs` and colours from the theme, passes `ui::scan`,
adds a `git-eze-cli` command for each new `Forge` call, uses fixture tests for each parser, and is run and
screenshotted (Dark and Light) with throwaway data.

0. **(Done, GitHub.)** **One Markdown view** (`src/ui/markdown.rs`): wraps `TextView::markdown` with link routing
   (`app::links::classify`: this repo's PR or issue opens in the app, commit jumps to the graph, else
   browser), the image policy (D1), inline parsers for `@login`, `#123`, `!123`, `AB#123` that skip code and
   URLs. The file preview moves to it; `markdown_lite` is deleted. Test: the #475 Dependabot body renders a
   3-column table with no `|` text.
1. **(Done; tabs are Alt+1..4, Ctrl+1..3 being taken; the files moved to `github/pr.rs`, not five files.)** **Header, actions and tabs**: split `views.rs` into `github/pr/{header,conversation,commits,files,checks}`
   (no behaviour change, own commit). Title wraps to 2 lines; a state pill with icon and word; branch chips;
   one facts strip (reviewers, assignees, labels, checks; empty groups hidden). One primary action chosen by
   state (Merge split button with allowed methods, Mark ready, Approve), a Review split button, Check out, and
   an overflow menu. Tabs (D2), Ctrl+1..4.
2. **(Done for GitHub, GitLab and Gitea/Forgejo; inline composer built (Ctrl+Enter sends); Azure DevOps and Bitbucket keep `timeline: false`, reasons in `rulebook/forges.md`.)** **Conversation timeline**: `TimelineItem` (comment, review, event) and `Forge::timeline` per backend
   (gh `pr view --json comments,reviews`, glab notes, tea comments, az threads, Bitbucket comments). Cards with
   face, login, time, edited mark, Markdown body; line comments grouped in place with Reply; an inline
   composer (Ctrl+Enter).
3. **(Done: commits by day with unfolding messages, Path/Tree files sharing the staging toggle, pending review for GitHub, GitLab and Gitea, Re-run failed per pipeline.)** **Commits, Files changed, Checks tabs**: commits by day with unfolding messages; files as path or tree
   opening the centre diff with line comments and a pending review (D4); checks grouped by pipeline with Re-run
   failed.
4. **(Done for GitHub, GitLab and Gitea/Forgejo, with CLI and the Open / Closed / Mine filter; Azure and Bitbucket keep `issue_view: false`.)** **Issue view**: `IssueDetail`, `Forge::issue`, `issue_comment`, `set_issue_state`, `create_issue` per
   backend (gh issue, glab, tea, az boards work items (D5)); sidebar click opens it; New issue in the section
   header; Open / Closed / Mine filter. CLI `issue.comment|close|reopen|create`.
5. **(Done for GitHub and GitLab, with CLI; label colours contrast-checked; other providers keep the flags off.)** **Labels, assignees, reviewers, close and reopen, edit comments**: `set_labels`, `set_assignees`,
   `request_reviewers`, `set_state`, `edit_comment`, plus `labels()` and `assignable_users()` for pickers;
   capability flags; searchable picker popovers from the facts strip.
6. **(Done for GitHub and GitLab (GitLab has no "run all again"); Azure, Gitea, Bitbucket off.)** **CI runs**: jobs, `run`, `job_log` (capped, D8), `cancel_run`, `rerun_all`; an in-app log pane (virtual
   list, ANSI stripped, Find); the sidebar ACTIONS rows open it. CLI `run.list|view|log|rerun|cancel`.
7. **(Done: GitHub reads allowed methods, Gitea drafts as `WIP:`, assignees in the create dialog (GitHub, GitLab); reviewers and labels in the create dialog not built.)** **Merge methods, draft, create PR everywhere**: the merge dialog offers only the repo's allowed methods;
   Gitea drafts (D3); the create dialog gains assignees, reviewers and labels where capable.
8. **Proof and docs**: a capability table test; real providers checked at the window
   (`docs/manual-checks.md`); `rulebook/forges.md`, `rulebook/ui.md`, the skills and `GLOSSARY.md` updated;
   answers to `decisions/pr-and-issue-views.md`; this plan deleted.

## Provider matrix (Y in the code today, P planned, N no machine command so hidden, ? decision)

| Action | GitHub | GitLab | Gitea/Forgejo | Azure DevOps | Bitbucket Cloud |
| --- | --- | --- | --- | --- | --- |
| Rendered body | P | P | P | P | P |
| Timeline read | P | P | P | P | P |
| Comment add / edit own | Y / P | Y / P | Y / P | Y / P | Y / P |
| Line comment / reply | Y / Y | Y / Y | Y / N | Y / Y | N / N |
| Approve / request changes | Y / Y | Y / N | Y / Y | Y / Y | Y / Y |
| Pending review | P | P | Y | N | N |
| Merge / allowed methods | Y / P | Y / P | Y / P | Y / fixed | Y / P |
| Draft toggle | Y | Y | ? (D3) | Y | Y |
| Close / reopen PR | P | P | P | P (abandon) | P / N |
| Labels / assignees on PR | P / P | P / P | P / P | P (tags) / N | N / N |
| Request reviewers | P | P | P | P | P |
| Runs list / log / re-run / cancel | Y / P / Y / P | Y / P / Y / P | ? (D3) | Y / P / N / P | P / P / ? / P |
| Issues view, comment, close | P | P | P | P (D5) | N |
| Create issue / PR | P / Y | P / Y | P / Y | P / Y | N / Y |

## Risks

- Images in bodies need the user's session: fetching them breaks the network rule (D1).
- Large bot bodies: cap with "Show all"; pre-parse off the UI thread if profiling shows a stutter.
- Mention and ref parsing must skip code and URLs: a wrong link is worse than none.
- Provider ids (GitLab user ids, Gitea label ids, Azure packed comment ids) cost one more read each; cache per
  open view only.
- Rate limits: detail, timeline and checks are read on open, refresh or after a write, never on re-render.
- Provider label colours must keep 4.5:1 contrast through `chip_fill` / `on_color`.

## Maintainer decisions

### D1. Should pictures inside pull request and issue descriptions be shown?

status: answered

**Evidence:** The file preview refuses every image (`src/ui/tab/file_preview.rs:389`); the app's only own
network is author pictures (AGENTS.md). PR pictures are usually private attachments that need the user's
session.

- **A. Never fetch; show the alt text as a link that opens the browser (recommended).** Example:
  "screenshot.png ↗" in the body. Drawback: no inline pictures.
- **B. Fetch public pictures over HTTPS with no credentials, behind a setting that is off by default.**
  Example: a public diagram shows, a private attachment stays a link. Drawback: widens the network rule.
- **C. Fetch through the provider's CLI so private pictures work.** Example: every screenshot shows inline.
  Drawback: one CLI call per picture, slow.

**Recommendation:** A, because it keeps the network rule as written and costs one click.

**Answer:** A (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).

### D2. How should the pull request view split its parts?

status: answered

**Evidence:** Today it is one long scroll (`views.rs`); #475 has 84 files and a long body, so checks and
commits sit far below.

- **A. Tabs: Conversation, Commits, Files changed, Checks (recommended).** Example: as on the provider's
  site; the header stays put. Drawback: a click to see checks.
- **B. One scroll with folding sections.** Example: as today but folded. Drawback: long bodies still push
  everything down.
- **C. Tabs, plus failing checks pinned under the header.** Example: "2 failing" visible on every tab.
  Drawback: one more line in the header.

**Recommendation:** A, because it matches what users know and keeps each part short.

**Answer:** A (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).

### D3. When a provider has a feature only on newer servers, or none at all, what should the app do?

status: answered

**Evidence:** Gitea Actions needs a recent server; Bitbucket has no re-run, only a new pipeline; Gitea drafts
are a `WIP:` title prefix (`rulebook/forges.md`: no machine output means unsupported).

- **A. Check once per repository and show the action only when it works (recommended).** Example: a new
  Gitea shows Checks, an old one does not. Drawback: one extra read per open.
- **B. Hide it on that provider altogether.** Drawback: users on new servers miss a working feature.
- **C. Offer close stand-ins (a new Bitbucket pipeline for re-run, `WIP:` for Gitea drafts).** Drawback:
  behaves a little differently from other providers.

**Recommendation:** A for availability, and C only for Gitea drafts, since `WIP:` is Gitea's own convention.

**Answer:** A, and C for Gitea drafts only (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).

### D4. Should comments on lines be sent at once, or gathered into one review?

status: answered

**Evidence:** `comment_on_lines` (`src/ui/tab/review.rs`) posts each at once. GitHub, GitLab and Gitea
support a pending review; Azure and Bitbucket do not.

- **A. Gather into a pending review where possible, send at once elsewhere (recommended).** Example:
  "3 pending comments · Submit review". Drawback: two behaviours by provider.
- **B. Always send at once, as today.** Drawback: the author gets a notice per comment.

**Recommendation:** A, because the author should get one notice per review.

**Answer:** A (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).

### D5. On Azure DevOps, which work item type and states should "New issue" and "Close" use?

status: answered

**Evidence:** Types and states depend on the project's process (Basic: Issue, To Do/Done; Agile: Bug,
Active/Closed).

- **A. Read the project's types and states once and use its first "proposed" and "completed" states
  (recommended).** Example: Basic projects get Issue and Done. Drawback: one more read.
- **B. Ask on first use and remember per repo.** Drawback: a question most users cannot answer.
- **C. No issue writes on Azure.** Drawback: half the feature missing there.

**Recommendation:** A, because it needs no question.

**Answer:** A (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).

### D6. Should ticking a checklist box in a description edit the description?

status: answered

**Evidence:** The kit's text view can report a toggle; every provider accepts a body edit.

- **A. Read-only checklists for now (recommended).** Example: boxes show their state; clicking does nothing.
  Drawback: ticking needs the website.
- **B. A tick rewrites and saves the body.** Drawback: can overwrite an edit made elsewhere meanwhile.

**Recommendation:** A, then B later with a check that the body is unchanged since it was read.

**Answer:** A (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).

### D7. Should labels show in the provider's own colours?

status: answered

**Evidence:** Providers return a colour per label; the app's rule is colours from the theme, and
`labels::chip_fill` / `on_color` already tint chips with readable text.

- **A. The provider's colour as a tint, text chosen for contrast (recommended).** Example: a green
  "dependencies" chip, readable in Dark and Light. Drawback: colours not from the theme.
- **B. All labels in one theme colour.** Drawback: labels lose their meaning at a glance.

**Recommendation:** A, because label colours carry meaning users chose.

**Answer:** A (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).

### D8. How much of a CI log should the app show?

status: answered

**Evidence:** GitHub job logs can be tens of megabytes; the app has no streaming log reader.

- **A. The last 10,000 lines, with "Open full log in browser" (recommended).** Example: a failed test's
  output is at the bottom. Drawback: early lines need the browser.
- **B. The whole log, in a virtual list.** Drawback: memory and read time on huge logs.
- **C. Failed steps only.** Drawback: per-provider step parsing; context lost.

**Recommendation:** A, because the failure is almost always at the end.

**Answer:** A (agent's choice, 2026-12-18: the maintainer asked for this work to be finished while away, so the recommendation is built; to confirm).
