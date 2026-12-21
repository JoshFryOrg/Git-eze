---
area: forges, ui
---

# Pull request and issue views, rendered and usable on every provider

The pull request view in tabs, the conversation, the issue view and one Markdown view. Rules:
`rulebook/forges.md`, `rulebook/ui.md` ("Markdown", "Pull request and issue views").

## Decisions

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

### D9. Which keys switch the pull request view's tabs?

status: answered

**Evidence:** The plan asked for Ctrl+1..4, but Ctrl+1, Ctrl+2 and Ctrl+3 already focus the graph,
files and diff (`src/ui/keymap.rs`, `focus-graph` and the next two); `ui::keymap::tests` refuses a key
bound twice.

- **A. Alt+1 to Alt+4 (recommended).** Example: Alt+4 shows Checks. Drawback: not the keys the plan named.
- **B. Take Ctrl+1..4 from the panes while a pull request is open.** Drawback: the same key does two things.

**Recommendation:** A, because no key changes meaning.

**Answer:** A (agent's choice, 2026-12-18, to confirm). Landed in `src/ui/keymap.rs` (`pr-tab-*`).

### D10. Where is a comment on a pull request or issue written?

status: answered

**Evidence:** The plan's phase 2 asked for an inline composer (Ctrl+Enter); the existing Comment
dialog (`Tab::text_dialog`) already sends Markdown through the same `Forge` call.

- **A. Keep the Comment dialog for now, reachable from the header and the end of the conversation (recommended).** Example: "Comment…" opens the box, Send posts it. Drawback: one more click than a box in place.
- **B. Build the inline composer now.** Drawback: more work before the other providers.

**Recommendation:** A, then B as a follow-up.

**Answer:** A (agent's choice, 2026-12-18, to confirm). The inline composer is now built too (`ui/tab/github/composer.rs`, Ctrl+Enter sends).

### D11. Choices made while building phases 2 to 7, to confirm

status: answered

**Evidence:** Built on `feat/pr-issue-views-2` (commits ccc3cf1 to 0ebbc1a).

- **A. As built (recommended).** Example: a pending review lives in memory per pull request and is lost if the
  app closes; GitLab has no "Run all again" (glab cannot); Azure DevOps sends each comment at once (no pending
  state); Gitea drafts are the `WIP:` title prefix; the Files tab uses the same Path/Tree toggle as staging;
  labels, people and run logs are GitHub and GitLab only for now; Azure and Bitbucket keep their issues and
  conversations in the browser. Drawback: a closed app drops an unsent review.
- **B. Keep pending reviews on disk.** Example: reopening the app shows the unsent comments. Drawback: typed
  text saved by the app, and a stale review after a force push.

**Recommendation:** A, because it adds no saved state.

**Answer:** A (agent's choice, 2026-12-18, to confirm).
