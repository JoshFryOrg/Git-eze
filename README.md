# RustyGit

A fast desktop Git client written in Rust with [GPUI](https://www.gpui.rs/). It has no accounts and no sign-in:
every Git operation runs **your own `git`**, and every GitHub operation runs **your own `gh`**, so your
credential helpers, SSH keys, signing, hooks and `gh auth` work exactly as they do in a terminal. Every command
it runs is shown in the command log, ready to paste.

## Build and run

Needs Rust (stable, via [rustup](https://rustup.rs)) and `git` 2.35 or newer on `PATH`.

- **Windows:** the MSVC toolchain and Visual Studio Build Tools with "Desktop development with C++".
- **macOS:** Xcode (for Metal).
- **Linux:** the Vulkan, X11/Wayland and xkbcommon development packages (see `.github/workflows/ci.yml`).

```sh
cargo run --release -- path/to/repo
```

Settings and the recent list live in the OS config folder, author pictures in the OS cache folder. Set
`RUSTYGIT_CONFIG_DIR` and `RUSTYGIT_CACHE_DIR` to use other folders (a test run, or trying the app without
touching your own settings).

Keys: `Ctrl+O` open, `F5` or `Ctrl+R` refresh, `Ctrl+`` ` command log, `↑`/`↓` or `j`/`k` move through the graph.

## Status

Under construction; see [plans/rustygit.md](plans/rustygit.md).

## License

MIT, see [LICENSE](LICENSE).
