# Release 0.1.6

Everything the maintainer asked for in 0.1.6 (2026-12-21 and 2026-12-22). Deleted when it lands.

## Phases

| # | What | State |
| --- | --- | --- |
| 1 | One label for `main` and `origin/main` without tracking; hover label stack flush; worktrees never listed or staged; fast-forward from branch menus | done |
| 2 | Up and Down in the file lists follow the rows on screen; a diff shows before its colours | done |
| 3 | The menus' compares pick both rows, as Ctrl+click does; the separate compare page is gone | done |
| 4 | Tabs drag as in a browser: live reorder, onto another window's tab bar, out to a new window under the pointer; the commit message being typed moves with the tab | done |
| 5 | Git fixes: pull with rebase keeps local merges; opening `upstream/x` never moves an `x` that follows another remote; inherited `GIT_DIR` and friends never aim the app at another repository; passwords in clone addresses never shown | done |
| 6 | Safety: Discard can be put back; changes that block a switch can be brought along or left in a stash | done |
| 6a | Every action shows that it is running: words, progress and Cancel in the header bar, a spinner where it acts, sections dimmed and buttons off until the result is drawn | done |
| 7 | Finding: branches and commits in the palette; the toolbar's branch name opens it | done |
| 8 | Lists: stage or unstage a folder; tags in version order with a next version offered; pull all in a workspace, catch-up only | done |
| 9 | Looks: file name before its folder; the commit button says what it does and why it can't; quiet Changed / All files; tab dots; "Uncommitted changes"; copy icon by the commit id; one-line changes banner; graph up to the scrollbar | done |
| 10 | Previews: fonts, and more PDF pages (`decisions/file-preview.md`, D5) | done |
| 11 | Installer: restyled screens, shown for updates too, with a ticked "Launch Git-eze" (D17) | done |
| 12 | Smaller and faster builds: measure, then cut (crypto library, embedded icons, duplicate crates, profile, parallel release jobs) | done |
| 13 | Word wrap in diffs: last, as the diff list draws rows of one height | done |
| 14 | Built-in terminal (reverses "out of scope" in `decisions/git-eze.md`); vet the terminal crates' licences first | done |
| 15 | HTTPS name and password sign-in, with a pasted token still offered first; handed to the user's git to keep (`git credential approve`), never stored here | done |
| 16 | Updates without `gh`: checks and downloads over HTTPS with the same checksum and confirm; `gh` stays the first choice | done |
| 17 | AI through a hosted service directly: off until set up, on a user action only, the same privacy filter and "what is sent" notice, the key in the system's credential store | done |
| 18 | Start a CI run | done |
| 19 | Saved release flows, your own may run programs, a repository's only git steps (D1) | done |
| 20 | Commits split by AI: grouped, edited, then made with one confirmation; plan and apply on the command line | done |
| 21 | Version, plugin, pictures, docs, full gate, pull request | |

Phases 15 to 17 change `AGENTS.md`'s non-negotiables ("No credential is kept", "the app's only network of its own"),
`rulebook/network-and-privacy.md`, `decisions/accounts.md` and `decisions/ai-assist.md`, each in the commit that
builds it. The maintainer's words (2026-12-22): "We should allow for HTTPS passwords also, however by default we want
to offer PAT tokens. We can offer direct calls out. For gh, we should ideally use that as it uses our PAT token flow,
but we should be open to how people work. We should add a built-in terminal. Then let's build all of the features."
Everything goes into 0.1.6 (maintainer, 2026-12-22).

## Maintainer decisions

### D1. Should a saved release flow be able to run commands someone typed?

status: answered

**Evidence:** a flow shared in the repository is a file others can change, and a typed command in it would run on
this machine; `AGENTS.md` says commands are never shell text.

- **A. Git steps only (recommended).** Example: fetch, merge, push and tag, with no `npm test`. Drawback: tests and
  deploys are run by hand, for example in the built-in terminal.
- **B. Commands too, approved on each machine.** Example: `npm test` is shown and runs after "Allow", and asks again
  when it changes. Drawback: a careless click runs someone else's code.
- **C. Commands only in flows you made yourself.** Example: your own "Release" can run `npm test`, but flows that
  came with a repo can only do git steps. Drawback: teammates can't share the test step.

**Recommendation:** A, because it covers a release safely and commands can be added later.

**Answer:** C (maintainer, 2026-12-22: "D1. C").

How the build reads that (an agent's reading, not the maintainer's words):

- Your own flows live in the app's settings, never in the repository. Only they may hold a command step.
- A flow file in the repository holds git steps only. One with a command step is refused with a plain message, never
  skipped silently.
- Sharing your own flow into the repository leaves no command step in it, and says so. Copying a repository's flow
  brings none in.
- A command step is one program and its arguments, run through `Runner` with no shell, so `&&` and pipes do not
  work; the field says so.
- The preview shows every step, commands in full, before anything runs.
