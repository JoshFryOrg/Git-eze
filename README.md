# Git-eze

[![PR checks](https://github.com/Rix-Group/Git-eze/actions/workflows/pr-checks.yml/badge.svg)](https://github.com/Rix-Group/Git-eze/actions/workflows/pr-checks.yml)
[![Release](https://github.com/Rix-Group/Git-eze/actions/workflows/deploy.yml/badge.svg)](https://github.com/Rix-Group/Git-eze/actions/workflows/deploy.yml)
[![Latest release](https://img.shields.io/github/v/release/Rix-Group/Git-eze)](https://github.com/Rix-Group/Git-eze/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Rix-Group/Git-eze/total)](https://github.com/Rix-Group/Git-eze/releases)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)
[![aislop](https://badges.scanaislop.com/score/Rix-Group/Git-eze.svg)](https://scanaislop.com/Rix-Group/Git-eze)
[![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-informational)](https://github.com/Rix-Group/Git-eze/releases)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange?logo=rust)](https://www.rust-lang.org)

Git made easy.

A fast desktop Git client written in Rust with [GPUI](https://www.gpui.rs/). It has no accounts and no sign-in:
every Git operation runs **your own `git`**, and every GitHub operation runs **your own `gh`**, so your
credential helpers, SSH keys, signing, hooks and `gh auth` work exactly as they do in a terminal. Every command
it runs is shown in the command log, ready to paste.

## Build and run

Needs Rust (stable, via [rustup](https://rustup.rs)) and `git` 2.35 or newer on `PATH`.

- **Windows:** the MSVC toolchain and Visual Studio Build Tools with "Desktop development with C++".
- **macOS:** Xcode (for Metal).
- **Linux:** the Vulkan, X11/Wayland and xkbcommon development packages (the list is in `ci/Dockerfile`).

From the Git-eze folder (the one this README is in):

```sh
cargo run --release
```

That reopens the windows and tabs from last time, or the welcome screen with your pinned and recent repos.

Settings and the recent list live in the OS config folder, author pictures in the OS cache folder. Set
`GIT_EZE_CONFIG_DIR`, `GIT_EZE_CACHE_DIR` and `GIT_EZE_DATA_DIR` to use other folders (a test run, or trying the app without
touching your own settings).

Keys: `Ctrl+O` open, `F5` or `Ctrl+R` refresh, `Ctrl+`` ` command log, `↑`/`↓` or `j`/`k` move through the graph.

## Command line

`git-eze-cli` (installed beside the app) reaches every setting and action: `git-eze-cli help` lists the commands,
`git-eze-cli schema --json` describes them for scripts. Add `--json` for one machine-readable answer; destructive
commands need `--yes` and show what they would do with `--dry-run`. Window and tab commands drive the running app
over a local, per-user channel (no network port). `git-eze <command>` works too.

```
git-eze-cli theme set light
git-eze-cli status --repo C:/code/project --json
git-eze-cli discard a.txt --dry-run
git-eze-cli repo open C:/code/project
```

## Claude Code plugin

The `git-eze` plugin teaches Claude to drive Git-eze through `git-eze-cli` safely. It is installed from this
repository (private, so your git needs access, e.g. `gh auth login && gh auth setup-git`), never published:

```
claude plugin marketplace add Rix-Group/Git-eze
claude plugin install git-eze@git-eze
```

Or in one step: `/plugin install git-eze --marketplace Rix-Group/Git-eze`. Without git access to the repository,
`git-eze-cli skill install` writes the same skill into `~/.claude/skills/git-eze`.

## AI assistance (optional)

With Claude Code (`claude`) installed and signed in, Git-eze can suggest a commit message (more features follow,
plan `ai-assist`). It runs your own `claude` with no tools, only when you ask, and shows what will be sent first;
ignored, binary, very large and secret-looking files are never sent. Turn it off in Settings, or for one
repository. From the command line: `git-eze-cli ai status` and `git-eze-cli ai commit-message` (sends only with
`--yes`).

## Status

Under construction; see [plans/git-eze.md](plans/git-eze.md).

## License

MIT, see [LICENSE](LICENSE).
