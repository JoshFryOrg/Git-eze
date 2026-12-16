# Rename the project to Git-eze

status: R0-R3 built on `phase/19a-rename` (2026-12-15), pushed; R4 done 2026-12-15 (below). Decisions D1-D3 answered.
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

## R0: the name check (2026-12-15)

No clash found. Searched:

- **The web** (`"git-eze" OR "Git-eze" git client`): no product or project by that name. Nearest names are unrelated
  (ezgit and eazy-git, small command-line helpers; GitEye, a discontinued CollabNet client).
- **crates.io**: `git-eze` does not exist; a search for `git-eze` returns nothing.
- **GitHub** (`gh search repos "git-eze in:name"`, `"giteze in:name"`): no repository named git-eze; `giteze` matches
  two personal repos with no description (`ezequielvalgar/giteze`, `giteze/APS`), not a product.
- **winget** (`winget search git-eze`): no package. **Homebrew**: no formula or cask (`formulae.brew.sh` 404 for
  both).

Not a legal trademark search (that needs a lawyer or the USPTO/EUIPO databases); nothing public uses the name.

## R1-R3: what was built (2026-12-15, branch `phase/19a-rename`)

Made from `origin/phase/20a-diff-view`, with `origin/phase/14a-release` merged in (the MSI, the release workflow and
`packaging/` live only there, and 14a also moved Windows assets to the GNU target, so renaming them needed both).

- **R1** (`feat: rename the app to Git-eze in code and on screen`): crate and binary `git-eze`; titles, strings,
  welcome, themes "Git-eze Dark/Light", icon resource `assets/icon/git-eze.rc`. `GIT_EZE_{CONFIG,CACHE,DATA}_DIR`
  (and `GIT_EZE_LOG_FILE`, `GIT_EZE_TEST_JOSH`) with `RUSTYGIT_*` read when unset. Folder migration
  (`settings::migrate_folder`): for an OS default folder only, `RustyGit` copied to `Git-eze` when the new one does
  not exist, via a `.<name>.copying` sibling renamed into place; a one-line notice in the first window. Not compiled
  into test builds; four tempfile tests. Old `rustygit undo/redo` reflog entries and `rustygit-josh-view` headers
  still read. The sequence-editor helper works as `git-eze --sequence-editor` (its integration test passes).
  Fixed on the way: the diff's Split choice is saved (`Settings::diff_split`).
- **R2** (`feat: updates find Git-eze releases...` and `build: rename the installer...`): the checker asks
  `Rix-Group/Git-eze` then `Rix-Group/RustyGit` (`updates::latest_app_release`, next name on "could not resolve to
  a repository", HTTP 404 or "release not found"), downloads from the repo it found; assets `git-eze-*` or
  `rustygit-*`, program `git-eze` or `rustygit` in an archive. MSI: ProductName, Manufacturer, shortcut,
  `%LocalAppData%\Programs\Git-eze`, `Software\Git-eze`, `git-eze.exe`; same UpgradeCode, so it replaces an
  installed RustyGit; new component GUIDs. Release title "Git-eze vX.Y.Z".
- **R3** (`docs: rename RustyGit to Git-eze...`): AGENTS, rulebook, path notices, skills moved to `git-eze-*`,
  GLOSSARY rows "Git-eze" and "RustyGit (retired name)", decisions, README with "Git made easy", CI cache ids.
  `plans/rustygit.md` keeps its name and history.

Verified: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` (326 + 1) green on Windows
MSVC. The release build was run with throwaway `GIT_EZE_*` folders: the title bar reads "New tab - Git-eze" and the
welcome shows "Git-eze" (screenshots in the session scratchpad). There is no About screen in the app yet, so none
was shot. The migration was not run against real folders on purpose (tests only). The release Docker build
ran locally (`packaging/Dockerfile`, 14 min) and produced `git-eze-0.1.0-{x86_64,aarch64}-unknown-linux-gnu.tar.gz`
and `git-eze-0.1.0-x86_64-pc-windows-gnu.msi`, each with its `.sha256`; the MSI was not installed.

What still says RustyGit, on purpose: the `RUSTYGIT_*` fallbacks, `OLD_APP_DIR` and the migration notice, the
`OLD_APP_REPO` update fallback and `rustygit-` asset/program names, old reflog and josh headers, tests of those,
the GLOSSARY retired-name row, the MSI comment about the shared UpgradeCode, and `plans/rustygit.md` links.

## R4: the maintainer's steps, the same day

1. Merge `phase/19a-rename` (PR into `develop`), then release it (the first Git-eze release) as usual. Builds from
   before R2 only know `Rix-Group/RustyGit`; GitHub's redirect covers them after the rename, as long as no new repo
   ever takes the old name.
2. GitHub > the repo > Settings > General > Repository name: `RustyGit` to `Git-eze`, Rename.
3. Do NOT create a new repo called `RustyGit` afterwards: it would break the redirect older builds rely on.

Then agents:

1. In every checkout and worktree: `git remote set-url origin https://github.com/Rix-Group/Git-eze.git` (or the
   SSH form); `git fetch` to check. Same for `C:\repos\RustyGit-plans`.
2. `gh repo view Rix-Group/Git-eze` and `gh release view -R Rix-Group/Git-eze` to confirm the checker's first
   name answers; nothing in the code changes (it already tries the new name first).
3. Grep the repo for `Rix-Group/RustyGit` and `github.com/Rix-Group/RustyGit` links
   outside the update fallback and plan history, and update them (badges, issue links, the org runner's config if
   it names the repo).
4. Check the self-hosted runner still picks up jobs for the renamed repo (runner registration follows a rename, but
   check one CI run).
5. Leave the main folder on disk as `C:\repos\RustyGit` unless the maintainer asks; renaming it breaks worktree links.
6. After one more release, consider dropping the `RUSTYGIT_*` env fallbacks (the plan said "for one release");
   keep the folder migration and the update fallback longer.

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

## R4: done (2026-12-15)

- The maintainer renamed the repository to `Rix-Group/Git-eze`; origin's URL was updated for every worktree.
- On `phase/21a-diff-polish`: the repo was grepped for `Rix-Group/RustyGit`. README, `RELEASING.md` and the
  workflows held no repo links (the workflows only name the org's runner). The two plan lines that described the
  update source now say `Rix-Group/Git-eze`. Left as they are, on purpose: `updates::release::OLD_APP_REPO`
  (the checker's old-name fallback) and the glossary and rulebook lines that describe that fallback.
- There were no published releases before the rename, so no old install depends on GitHub's redirect from the old
  name. Steps 4 (a CI run on the renamed repo) and 6 (dropping `RUSTYGIT_*` fallbacks) stay open.
