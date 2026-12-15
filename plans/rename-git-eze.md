# Rename the project to Git-eze

status: planned (2026-12-15), nothing built. Decisions D1-D3 are below.
branch: `plan/forges-and-next` holds this plan. The build is one branch, `phase/19a-rename`, made from the tip of the
stack when it runs, so every phase already built is renamed in one go.

## Why (the maintainer's direction)

> "rename the project to `Git-eze - A nod to Rust-eze and the ease of use.`" (maintainer, 2026-12-15)

The name says what the simplicity plan is for: git made easy.

## What changes

Every place the name RustyGit appears, in four groups:

1. **What users see:**
   - the window title and the About screen;
   - the welcome screen and `ui/strings.rs`;
   - the app icon's tooltip;
   - the installer (the MSI ProductName, its shortcuts, and the folder `%LocalAppData%\Programs\Git-eze`);
   - the release asset names;
   - the README.
2. **Programs and code:**
   - the Cargo package and binary names (`git-eze`, D2), and the CLI plan's second program (`git-eze-cli`);
   - the Claude Code plugin and skill name (`git-eze`);
   - the `RUSTYGIT_*` environment variables, which become `GIT_EZE_*`, with the old names still read for one release;
   - the josh private ref namespace stays `refs/josh/`, and the backup-ref namespace (next-features N1c), which is not
     built yet, becomes `refs/git-eze/backup/`.
3. **The user's data, which must not be lost:**
   - The config, cache and data folders move from `RustyGit` to `Git-eze` in the OS folders.
   - On first start of the renamed app, if the old folder exists and the new one does not, it is copied (never moved),
     and a one-line notice says so.
   - Settings, the session, gh account folders, josh views and the avatar cache all carry over.
   - A test covers the migration with throwaway folders.
4. **Repo and docs:**
   - `AGENTS.md`, the rulebook, skills (`rustygit-*` become `git-eze-*`), `GLOSSARY.md`, `decisions/` and `plans/`;
   - `.github` workflows and the update checker's release repo name;
   - the repository name on GitHub (D3). GitHub redirects the old URL, but the update checker should use the new
     name, with the old one as a fallback.

Updates keep working across the rename. The last RustyGit release must find the first Git-eze release: either the
repo name stays the same until after that release, or the old release checks both names.

## Phases

- **R0:** Check the name. Search for existing products, crates.io, GitHub, and the package managers (winget, Homebrew)
  for "Git-eze" and "git-eze". Record what was found. This also covers D1's trademark question.
- **R1:** Rename the code and the user-visible text, and migrate the data folders. Rename the env vars, keeping the
  old names as fallbacks. Run the gates and screenshots.
- **R2:** Rename packaging and releases (MSI, assets, release workflow, update checker with fallback). Dry-run the
  release Docker build.
- **R3:** Rename the docs and skills, and update the glossary row with "RustyGit (retired name)".
- **R4:** The maintainer renames the GitHub repository on the same day as R1 lands (D3). Agents then update the remote
  URLs, and the update checker tries the new name first, then the old one.

## Maintainer decisions

### D1. Should the "nod to Rust-eze" be written anywhere public?

status: answered

**Evidence:** Rust-eze is a brand from Pixar's *Cars* films (Disney). A similar product name is usually fine for an
unrelated product, but writing the reference into the README or About screen links the two in public.

- **A. Keep the tagline "Git made easy" in public, and record the nod only in this plan (recommended).** Example: the
  About screen says "Git-eze: Git made easy". Drawback: the joke stays private.
- **B. Say it in the README.** Example: "Git-eze: a nod to Rust-eze and the ease of use." Drawback: it invites a
  brand complaint and suggests a link that doesn't exist.

**Recommendation:** A, because the name works without explanation and carries no brand risk.

**Answer:** A: in public it says "Git made easy"; the nod stays in this plan only (maintainer, 2026-12-15).

### D2. What should the program be called on the command line?

status: answered

**Evidence:** A hyphen in a binary name is legal, but awkward to type. The CLI plan adds a second program for
scripting.

- **A. `gitez` and `gitez-cli` (recommended).** Example: `gitez .` opens the app here. Drawback: it doesn't spell out
  the full name.
- **B. `git-eze` and `git-eze-cli`.** Example: `git-eze .`. Drawback: git treats any `git-*` program on PATH as a
  subcommand, so `git eze` would run it. That may surprise people, or be a feature.

**Recommendation:** A, because it is short and doesn't hook into git's subcommand lookup.

**Answer:** B, `git-eze` and `git-eze-cli` (maintainer, 2026-12-15). `git eze` working as a git subcommand is accepted.

### D3. When should the GitHub repository be renamed?

status: answered

**Evidence:** The update checker finds releases by repo name (`src/updates/`). GitHub redirects renamed repos, but
the redirect breaks if a new repo later takes the old name.

- **A. After the first Git-eze release, with the checker trying the new name and then the old (recommended).**
  Example: users on RustyGit 0.1.x update to Git-eze 0.2.0, then the repo is renamed. Drawback: for a while the
  repo name and the app name differ.
- **B. At the same time as R1.** Example: everything is renamed in one day. Drawback: anyone on an old build relies
  on GitHub's redirect to find updates.

**Recommendation:** A, because no one is stranded on an old version.

**Answer:** B, the same day as the code rename (maintainer, 2026-12-15). So the last RustyGit release must also check the new repo name, or rely on GitHub's redirect: R2 adds that fallback in a RustyGit release before the rename.
