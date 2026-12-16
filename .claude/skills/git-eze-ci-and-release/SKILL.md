---
name: git-eze-ci-and-release
description: >-
  Use in Git-eze before changing .github/workflows/, ci/Dockerfile, packaging/ or RELEASING.md, when a CI or
  release run fails on the runner, when adding a build target (a new OS or CPU), when the Windows
  release renders nothing or the shaders fail to compile, or when moving VKD3D_COMMIT. For the gate itself and
  where code goes use git-eze-gate-and-structure.
---

last-verified: 2026-12-16

# Git-eze: CI, cross-builds and releases

Written by agents and can be wrong: the maintainer is the authority. A living file: the change that makes it wrong
updates it in the same commit. The rules are in `rulebook/project-and-stack.md` ("The gates") and
`rulebook/dependencies.md` (hand pins); the platform table is the plan's "Platform support". This skill carries
why the pipeline looks the way it does, and the traps found building it (phases 13f and 14a, 2026-12-14/15).

## Why everything runs inside `docker build`

- Both workflows run on `ubuntu-latest` (maintainer, 2026-12-16). Earlier, on a self-hosted runner, a job `container:` failed with
  `/__e/node24/bin/node: no such file or directory` (run 49331793247, 2026-12-14): the runner cannot mount its
  own Node externals into a job container, so every `uses:` step inside it dies. `docker build` sends its context
  over the Docker API instead, so it works whether or not the runner itself runs in Docker
  (header of `ci/Dockerfile`).
- BuildKit cache mounts (`--mount=type=cache` for the cargo registry and `target/`, ids `git-eze-*`) keep the
  build incremental on one Docker host only. A hosted runner starts empty, so there the Docker gate rebuilt GPUI
  five times over (two x86_64 builds, two aarch64, one Windows) and took 25 minutes (run 49829424749,
  2026-12-16). So a pull request runs only the Linux gate, natively, with `Swatinem/rust-cache` (job `check`),
  and the Docker cross-lint and native Windows and macOS jobs run in `deploy.yml` before a release. A manual
  run on a branch with no PR (`gh workflow run`) went against the maintainer's rule and was cancelled
  (2026-12-16): only a PR or a tag starts CI. Docker still holds the cross
  toolchains, which need multiarch apt sources the hosted image does not set up.
- Release assets leave the build with `docker build --output type=local,dest=dist` from a final `FROM scratch`
  stage (`packaging/Dockerfile`, stage `dist`): no bind mount, which the runner could not give a container either.

## Prove a CI change locally before pushing

Docker Desktop on the maintainer's machine runs the same Dockerfiles:
`docker build -f ci/Dockerfile .` and `docker build -f packaging/Dockerfile --output type=local,dest=<scratch>/dist .`.
A pushed guess costs a full runner cycle; every claim in the Dockerfile headers ("proved with docker build") was
made this way. Say in the commit what was run locally and what only CI will show.

## The cross-build matrix, and its limits

| Target | How | Why not more |
| --- | --- | --- |
| x86_64 Linux | native in the image | |
| aarch64 Linux | Debian multiarch: `dpkg --add-architecture arm64`, the GPUI `-dev:arm64` packages, `gcc-aarch64-linux-gnu`, `PKG_CONFIG_*` env | linked, never run (no arm64 machine or emulation) |
| x86_64 Windows | `x86_64-pc-windows-gnu` + mingw-w64 | compiles every `cfg(windows)` path with no Microsoft SDK licence |
| Windows MSVC from Linux | not adopted | needs the Windows SDK (gpui wants `llvm-rc`, aws-lc-sys wants SDK headers); `cargo-xwin` downloads them under Microsoft's licence, which is the user's to accept |
| macOS | nowhere | aws-lc-sys runs `cc -arch arm64`, which Debian's gcc rejects, and wants `CoreServices.h`: Apple's clang and SDK only |
| Windows arm64 locally | not yet | needs the VS "MSVC ARM64 build tools" component; without it aws-lc-sys finds no arm64 `cl.exe` |

A failure that shows only in a cross step is usually a missing `:arm64` package or a `cfg(windows)` path.

## gpui's Windows shaders (D16, answered B)

- gpui's d3d11 renderer compiles its HLSL with Microsoft's `fxc.exe` in a release build, and fxc runs only on
  Windows. A cross build instead reads precompiled `.cso` files from `GPUI_SHADERS_DIR`.
- `packaging/package.sh` compiles them with `vkd3d-compiler` (vkd3d-shader, LGPL, a build-time tool only, nothing
  ships) to DXBC shader model 4.1, reading the module list and profiles from the `gpui_renderer_d3d11` crate's own
  `build.rs`, and stops loudly if that file changes shape. So a gpui bump needs no hand step unless it does.
- vkd3d releases up to 1.19 reject `SV_ClipDistance` (used by the sprite shaders), so `VKD3D_COMMIT` pins a master
  commit, checked by `git rev-parse HEAD` after fetch. Moving it is in `rulebook/dependencies.md`.
- `dxc` is no substitute: it emits DXIL (shader model 6), which the d3d11 renderer cannot load.
- Symptom of getting this wrong: a Windows release exe that opens a blank or black window.

## The Windows installer and the console

- The `.msi` is built on Linux by `wixl` (msitools) from `packaging/windows/git-eze.wxs`, per-user (no admin
  prompt); the updater runs it with `msiexec` (D14).
- Bookworm ships wixl 0.101: it aborts on `UI` and component `Condition`, and has no `Environment` compiler.
  Current upstream supports these, but do not assume the release image does. Keep wixl for the existing package;
  `finalize-msi.sh` uses msitools' `msibuild` to import `packaging/windows/tables/*.idt` and set the PATH component
  condition. These are native MSI tables/actions, no executable custom action. `ADD_CLI_TO_PATH=1` is the checked
  default; clearing the checkbox (or `ADD_CLI_TO_PATH=0` unattended) skips only `CliPath`.
- `Environment` uses `=-PATH`, `[~];[INSTALLDIR]`: append a user PATH segment, remove that segment on uninstall,
  preserve the rest. Never write the entire PATH in a registry value. Inspect `Environment`, `Component`, UI and
  both action sequences in a built MSI; table inspection does not prove Windows install/uninstall or visible UI.
  Sources: [upstream wixl](https://github.com/GNOME/msitools/tree/master/tools/wixl),
  [MSI Environment table](https://learn.microsoft.com/en-us/windows/win32/msi/environment-table).
- The release exe is a GUI-subsystem binary (`windows_subsystem = "windows"` in `src/main.rs`, release only), so it
  has no console: run from a terminal it prints nothing, `--version` included. Anything meant for a terminal (a
  command-line tool) needs its own console-subsystem binary; do not try to attach a console from the GUI one.

## Asset names are a contract

`package.sh`'s `TARGETS` line and asset names must match what `updates::release` looks for; the test
`release::tests::package_script_targets_match_the_updater` reads that line, so keep it one line. A tag must equal
`Cargo.toml`'s version (`deploy.yml` checks it).
