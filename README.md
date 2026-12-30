<p align="center"><img src="assets/icon/icon-256.png" alt="Git-eze logo" width="128"></p>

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
it runs is shown in the command log, ready to paste, and your own shell is one click away in a built-in terminal.

![Git-eze showing a repository's history, branches and uncommitted changes](docs/images/main-window.png)

| A commit's diff | The light theme |
| --- | --- |
| ![A commit's change shown as a diff](docs/images/diff.png) | ![The main window in the light theme](docs/images/main-window-light.png) |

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

Keys: `Ctrl+O` open, `F5` or `Ctrl+R` refresh, `Ctrl+`` ` command log, `↑`/`↓` or `j`/`k` move through the graph,
`Ctrl+Shift+F` / `L` / `K` fetch, pull and push, `Ctrl+Shift+B` then `Enter` goes back to the branch you came from. Drop a folder on the
window to open it.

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
repository, not a plugin registry:

```
claude plugin marketplace add Rix-Group/Git-eze
claude plugin install git-eze@git-eze
```

Or in one step: `/plugin install git-eze --marketplace Rix-Group/Git-eze`. Offline,
`git-eze-cli skill install` writes the same skill into `~/.claude/skills/git-eze`.

## AI assistance (optional)

With Claude Code (`claude`) or OpenAI's Codex (`codex`) installed and signed in, Git-eze can suggest a commit message (more features follow,
`decisions/ai-assist.md`). It runs your own program with its tools turned off, only when you ask, and shows what will be sent first;
ignored, binary, very large and secret-looking files are never sent. Turn it off in Settings, or for one
repository. It can also split your uncommitted changes into several commits: you edit the messages and move changes
between them before anything is committed. With both, pick one in Settings. With neither, you can set up an Anthropic API key in Settings
instead: the key is kept in your
system's credential store, and each request is charged to your Anthropic account. From the command line: `git-eze-cli ai status` and `git-eze-cli ai commit-message` (sends only with
`--yes`).

## Built entirely by AI agents

Every line of Git-eze (the Rust code, tests, CI, installers, this README) was written by AI coding agents, chiefly
Claude Code. One person, the maintainer, decides what is built, answers the agents' questions, looks at the
running app and merges. Nobody types the code by hand.

How that is kept honest:

- **Written rules the agents read first.** [AGENTS.md](AGENTS.md) is the index; [rulebook/](rulebook) holds every
  rule with its reason (privacy, how git is called, the UI rules); `.claude/skills/` holds the reasoning behind
  each part of the app. When an agent finds a rule wrong it asks, and the fix lands in the same change.
- **The maintainer's answers are kept.** Each choice an agent can't make alone (a new dependency, a change of
  direction, anything a user would notice) is asked as a short question with options and a recommendation, and
  the answer is recorded in [decisions/](decisions) or the plan in flight. Work moves on around open questions.
- **Plans for larger work.** Each feature is planned in [plans/](plans) before it is built, phase by phase, and
  the plan is deleted when it lands.
- **Checked like any code.** Every pull request runs `cargo fmt`, `clippy` with warnings as errors, the full test
  suite (tests never touch a real repository) and an [aislop](https://scanaislop.com) scan. A release tag builds
  and tests on native Linux, Windows and macOS runners before anything is published.
- **Run and looked at.** Agents run the real app with throwaway settings, drive it and attach screenshots to the
  pull request as evidence before it is merged.
- **Our own code.** MIT; code under copyleft licences is never copied, and every bundled component's licence is
  shown in Settings, About.

## Contributing

Pull requests are welcome, written by you, by an AI agent, or both. See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

MIT, see [LICENSE](LICENSE).
