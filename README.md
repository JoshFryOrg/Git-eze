# Git-eze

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
touching your own settings). The names from before the rename (`RUSTYGIT_CONFIG_DIR` and the rest) still work.
The first start after the rename copies an existing `RustyGit` folder to `Git-eze`, leaving the old one in place.

Keys: `Ctrl+O` open, `F5` or `Ctrl+R` refresh, `Ctrl+`` ` command log, `↑`/`↓` or `j`/`k` move through the graph.

## Status

Under construction; see [plans/rustygit.md](plans/rustygit.md).

## License

MIT, see [LICENSE](LICENSE).
