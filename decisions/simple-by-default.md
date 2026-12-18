---
area: ui
---

# Simple by default: "easy to use and to configure"

The maintainer's direction (2026-12-15) that the app does a step rather than explains it, asks one question at a
time and keeps machinery out of the main view. The eight rules live in `rulebook/ui.md`, "Simple by default"; the
reasoning in the `git-eze-ui-and-layout` skill. The plan `simple-by-default` was closed on 2026-12-17 (S0-S4
built). The S5 usability pass is a session with a person new to the app: the script is
`docs/usability-script.md`. D5-D7 were D3, D2 and D1 of the plan's third pass, renumbered here.

## Decisions

### D1. Should this plan come before the CLI, AI, forge and next-feature plans?

status: answered

**Evidence:** The token card (`phase/15b-token-login`, screenshot `scratchpad/tokenlogin/s3.png`) shows how fast
screens grow without rules. The CLI and AI plans each add a Settings section and several dialogs.

- **A. Yes: S0 to S3 first, then the other plans follow the rules (recommended).** Example: AI settings arrive as
  one switch plus "More options", not a new long page. Drawback: CLI and AI start a few phases later.
- **B. Only S0 (the rules) first; S1 to S5 run alongside the others.** Example: new screens follow the rules, but
  the old ones stay as they are for longer. Drawback: the app is uneven for a while.

**Recommendation:** A, because the sign-in and Settings fixes touch the same code the CLI and AI plans would extend.

**Answer:** A, simplicity first (maintainer, 2026-12-15).

### D2. Which sign-in should the flow put first?

status: answered

**Evidence:** Your locked-down machines use a pasted fine-grained token (your sheet, 2026-12-15). Most personal
machines sign in fastest through the browser (`gh auth login --web`).

- **A. Browser first, "Paste a token" one click away (recommended).** Example: most people click Next and approve in
  the browser. Drawback: on locked-down machines it takes one extra click.
- **B. Paste a token first.** Example: matches your work sheet exactly. Drawback: slower for everyone else, who first
  have to make a token.
- **C. Remember the last way used on this machine.** Example: after the first time, it opens on whatever you used.
  Drawback: the first time is still a guess.

**Recommendation:** C with A as the first-time default, because each machine soon opens on the way it uses.

**Answer:** Paste a token is the default, and the browser login is still offered (maintainer, 2026-12-15). S1's first screen therefore opens on "Paste a token".

### D3. Should the welcome flow show on first launch?

status: answered

**Evidence:** Today the first launch opens an empty window, and every setup step is reached through Settings
(`src/ui/app_state.rs::open_initial`).

- **A. Yes, three short screens that can be skipped (recommended).** Example: open a repo, sign in or skip, pick a
  theme, and you're in. Drawback: one more thing to keep up to date.
- **B. No: an empty window with three big buttons (Open, Clone, Sign in).** Example: the same choices, on one
  screen. Drawback: no theme choice, and no gentle check that the tools are installed.

**Recommendation:** A, because it is the moment people decide whether the app is simple.

**Answer:** A, three screens that can be skipped (maintainer, 2026-12-15).

### D4. Should a push to GitHub open the sign-in dialog when git already has a login?

status: answered

**Evidence:** In S1 (`phase/18b-simple-signin`), a push opens the dialog only when there is no gh account AND git has
no credential helper. Many people push through a credential manager and never set up gh.

- **A. Only when git has no login either (recommended, as built).** Example: someone using a credential manager pushes
  as before, and sees sign-in only when starting a pull request. Drawback: their repo isn't tied to a chosen gh account.
- **B. Always, when there is no gh account for the repo.** Example: every push from a repo without an account
  offers sign-in first. Drawback: it gets in the way of people whose pushes already work.

**Recommendation:** A, because it never blocks a push that works today.

**Answer:** Ask the user (maintainer, 2026-12-16): when git can already push but the repo has no gh account, the push goes ahead and the app asks once whether to sign in to GitHub for this repo (Yes / Not now); it never blocks the push.

### D5. When git stops for conflicts, should the window show one bar or two?

status: applied

**Evidence:** shots `47` and `52`: a red bar ("Stopped for conflicts. Press Resolve ... or press Abort ...") sits
above the yellow bar ("A cherry-pick is in progress. 1 file needs you." with Resolve, Continue, Skip, Abort);
both say what to do next (`history.rs` `explain`, and the in-progress bar).

- **A. One bar: the yellow one (recommended).** Example: only "A cherry-pick is in progress. 1 file needs you."
  with its buttons. Drawback: the plain "press Resolve, then Continue" hint goes; the buttons carry it.
- **B. Keep both.** Example: as now. Drawback: two bars and about 90px say the same thing.
- **C. One bar with the longer text.** Example: the yellow bar reads "Stopped for conflicts: press Resolve, then
  Continue." with its buttons. Drawback: a longer line wraps on narrow windows.

```text
A:  [ A cherry-pick is in progress. 1 file needs you.   Resolve  Continue  Skip  Abort ]
B:  [ Stopped for conflicts. Press Resolve ... or press Abort ...           Dismiss ]
    [ A cherry-pick is in progress. 1 file needs you.   Resolve  Continue  Skip  Abort ]
```

**Recommendation:** A, because the buttons already say the next step and one bar keeps the graph higher.

**Answer:** A, only the yellow bar (maintainer, 2026-12-16).

**Applied** (2026-12-16, `next/0.1.2`): the red bar no longer shows a stop for conflicts
(`history::shows_as_error`); a real error stays red. Test: `a_stop_for_conflicts_is_not_shown_as_a_red_error`.

### D6. How should the diff show where one hunk ends and the next begins?

status: applied

**Evidence:** shot `a13`: the kit's 4px divider is `muted` at 35% opacity, a shade off the background; the kit has no
option for its colour (`issues/gpui-kit-diff-unified-width-and-divider.md`).

- **A. A stronger muted colour in the themes (recommended).** Example: a line the colour of the panel borders
  between hunks. Drawback: inline code in PR text and empty-state circles get a little darker too.
- **B. Show "N lines hidden" rows.** Example: `12 lines hidden` in small grey text between hunks. Drawback: a
  24px row per hunk, more text.
- **C. Wait for gpui-kit.** Example: nothing changes now. Drawback: hunks run together until upstream acts.

```text
A:  9  row 9          B:  9  row 9
    ─────────────         ··· 12 lines hidden ···
    22 row 22             22 row 22
```

**Recommendation:** A, because it keeps the thin divider the maintainer chose and only makes it visible.

**Answer:** Build our own diff component if gpui-kit can't do it (maintainer, 2026-12-15). Tints reach the right edge, and the divider between hunks is drawn by us in a theme colour that is easy to see. This lands together with N2i (whitespace and word-level diffs), which needs the same control over rendering.

**Applied** (2026-12-15, `phase/20a-diff-view`, commits `9c7dfdc`, `92daa6b`): our own diff view,
`ui::workspace::diff_view`, replaces gpui-kit's everywhere. Tints fill the pane; each hunk has a divider in the
theme's border colour saying "Lines 10–24 · fn name" with its Stage / Unstage / Discard. No syntax colours (the
kit's highlighter is crate-private). The issues/ file is deleted.

### D7. Should the welcome card keep one height on every step?

status: applied

**Answer:** A, fixed height with the footer pinned; and only one Skip on step 2 (maintainer, 2026-12-15).
Landed in `9cec24a` (`WELCOME_CARD_H`, shots `d-welcome1`-`3`).
