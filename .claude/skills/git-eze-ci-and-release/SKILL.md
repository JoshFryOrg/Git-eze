---
name: git-eze-ci-and-release
description: >-
  Use in Git-eze before changing .github/workflows/, ci/Dockerfile, packaging/ or RELEASING.md, when a CI or
  release run fails on the runner, when adding a build target (a new OS or CPU), when the installer or the
  bundled PDFium misbehaves, or when moving the PDFium or WiX pins. For the gate itself and where code goes use
  git-eze-gate-and-structure.
---

last-verified: 2026-12-22

# Git-eze: CI and releases

Written by agents and can be wrong: the maintainer is the authority. A living file: the change that makes it wrong
updates it in the same commit. The rules are in `rulebook/project-and-stack.md` ("The gates") and
`rulebook/dependencies.md` (hand pins); the platform table is the `git-eze` plan's "Platform support". This skill
carries why the pipeline looks the way it does, and the traps found building it.

## Two workflows, and nothing else starts CI

- `pr-checks.yml`: a pull request runs the Linux gate natively on `ubuntu-latest` with `Swatinem/rust-cache`.
  Leave it alone unless asked.
- `deploy.yml`: a version tag (or the maintainer's manual run for an existing tag). One `platform` job per target
  and task (`lint`, `test`, `build`), each on its native runner and all at once, then `windows-msi`, then one
  `publish` job that needs them all.

An agent never starts a run (`gh workflow run`, a re-run, a tag). A manual run on a branch with no PR went against
the maintainer's rule and was cancelled (2026-12-16).

## Why native runners, not Docker cross-builds (maintainer, 2026-12-16)

Up to 0.1.1 every asset was built inside `docker build` on one Linux runner: aarch64 through Debian multiarch,
Windows through mingw (`x86_64-pc-windows-gnu`), with gpui's Direct3D shaders compiled by a pinned `vkd3d-compiler`
because `fxc.exe` runs only on Windows, and the `.msi` by wixl plus hand-imported MSI tables (wixl 0.101 could not
compile UI or `Environment`). Hosted runners start with empty BuildKit caches, so GPUI was rebuilt five times over
(25 minutes, run 49829424749). With the repository public, hosted Windows, macOS and arm64 Linux runners are free,
so each platform now builds itself: no shader workaround (MSVC builds run fxc), no mingw, no multiarch, a real WiX,
and macOS at last (Apple's SDK is only on a Mac). `ci/Dockerfile` survives only as
the local Linux gate from Windows.

## The platform jobs, step by step

Lint, test and build were one job until 0.1.5, one after another: 255 to 440 s, 415 to 590 s and 705 to 1061 s. They
share almost no compiled code (type checks, a debug build, a release build), so since 2026-12-22 they are separate
jobs and a platform takes as long as its slowest. The tag's cargo cache is gone: GitHub lets a tag read only its own
and the default branch's caches, so no release ever found one, and a publishing job restores nothing.

| Step | Why |
| --- | --- |
| Tag equals `Cargo.toml` version | refused early on every runner, before minutes are spent |
| apt packages (Linux) | GPUI's xkbcommon, wayland, vulkan, xcb, fontconfig, freetype (the same list as `ci/Dockerfile`) |
| lint: clippy; test: `packaging/pdfium.sh`, `nextest --no-fail-fast` | the gate on that platform; all failures listed at once; with `GIT_EZE_TEST_PDFIUM` set, the PDF tests draw with the library that ships |
| build: `packaging/package.sh <target> dist` | PDFium download + SHA-256, `ci/licences.py` (the licence list, so it always has the exact versions shipped; the committed copies may lag), `cargo build --release --locked`, the package, a check of what is in it, `.sha256`; on Windows the programs go to `windows-msi` as `payload-<target>` |
| `windows-msi` (Linux, `ubuntu:26.04` container) | `packaging/windows/msi.sh <target> payload dist`: wixl 0.106 packs the `.msi`, then `msiinfo export` checks the screens, PATH entry, condition, upgrade code and files |
| `sign-programs`, `sign-msi` (x64 Windows) | skipped until the variable `SIGNING_ACCOUNT` is set (`RELEASING.md`). On, artifacts go `payload` > `signed` > `unsigned` > `asset`, and the `.sha256` is written again after signing. A job after a skipped one is skipped too unless its `if` says otherwise, hence the `!cancelled()` conditions |
| `upload-artifact` `asset-<target>` | `publish` downloads them all with `merge-multiple` |

`publish` uploads each job's assets as they are. From 0.1.3 there is no copy under the old
`-x86_64-pc-windows-gnu.msi` name (decisions/release-pipeline.md D2): a 0.1.0 install, whose updater asks for that
name, is updated by hand once.

## Asset names are a contract

`package.sh`'s `TARGETS` line and asset names must match what `updates::release` looks for
(`app_target` is `Platform::target`: MSVC on Windows); the test
`release::tests::package_script_targets_match_the_updater` reads that line, so keep it one line. Every tarball holds
the program, `git-eze-cli` and the PDFium library, which `updates::self_update` swaps in beside the program
(`Platform::pdfium_library`); on Windows the `.msi` carries it.

## PDFium (file previews draw PDF pages)

- bblanchon/pdfium-binaries, non-V8, pinned by tag and our own SHA-256 per target in `pdfium.sh` (the project
  publishes no checksums; ours matched GitHub's recorded digests). Moving it: `rulebook/dependencies.md`.
- `pdfium-render` binds it at run time from beside the executable (`app::file_preview::pdf_render`), once per
  process, so a dev build without the library falls back to the page-count summary. A second `bind_to_library`
  in one process errors (`PdfiumLibraryBindingsAlreadyInitialized`): the module keeps one `Pdfium` behind a
  `OnceLock`.
- Local proof: download the target's `.tgz`, then
  `GIT_EZE_TEST_PDFIUM=<path to pdfium.dll> cargo test --lib draws_the_first_pages`. With the variable unset the
  test passes without checking anything; set it to a wrong path to see it fail.

## The Windows installer

- `packaging/windows/git-eze.wxs` is WiX v3-schema source built by wixl 0.106 (`wixl --ext ui -a x64 -D ...`, in
  `packaging/windows/msi.sh`; `--ext ui` is what makes wixl write the dialog tables). The screens are our own
  `<UI Id="GitEzeUI">` in a `Fragment`, pulled in by `<UIRef>` (wixl rejects `<UI>` directly under `<Product>`): `PathOptions` (the PATH checkbox, first install only), `ProgressDlg`
  (modeless), `DoneDlg`, `CancelledDlg`, `FailedDlg` (shows `[MsiLogFileLocation]`), on `OnExit` success, cancel
  and error. `tests/installer.rs` reads the source; `msiinfo export <msi> <Table>` shows what a built MSI holds. wixl
  has no `RemoveFolder Directory=` and no arm64 label (the arm64 package is labelled x64).
- **Looks** (2026-12-22): every screen is 370 x 184 dialog units, half the usual height, because Windows Installer
  scales a picture to its control and MSI pictures are BMP only: the header is a small plain square stretched across plus an
  icon tile (`make_header.py` draws them from the app icon; run it again when the icon changes).
- **An update shows the same screens** (`GITEZE_UPDATE=1`, the property `updates::release::msiexec_args` passes, leaves
  out `PathOptions`). `DoneDlg`'s ticked box runs `LaunchApp` (type 210: the installed exe, not waited for) from its
  Finish button, before `EndDialog`. It is in no sequence, so it runs as the user and never in a silent install.
- **wixl traps**: it drops a `<Publish>` element's inner text (use the `Condition` attribute), and `msiinfo export
  <msi> Binary` writes files into the current folder, so check pictures with `msiinfo streams`.
- **Look at a screen without installing**: Windows Installer's automation object has `EnableUIPreview` and
  `ViewDialog`; capture the window with `PrintWindow`. Tick boxes are drawn empty there whatever their property holds.
- `Environment` with `Action="set" Part="last" Permanent="no" System="no"` writes `=-PATH` / `[~];[INSTALLDIR]`:
  one user PATH segment, removed on uninstall. The `CliPath` component's `Condition="ADD_CLI_TO_PATH = 1"` lets the
  checkbox (or `ADD_CLI_TO_PATH=0` unattended) skip only that.
- Per-user (`Scope="perUser"`) under `%LocalAppData%`: each component's key path is an HKCU registry value (ICE38).
- Never install a test `.msi` on the maintainer's machine: Git-eze is really installed there, and the same
  UpgradeCode would replace it. Use Windows Sandbox or a VM.
- The release exe is a GUI-subsystem binary (`windows_subsystem = "windows"` in `src/main.rs`, release only), so it
  prints nothing to a terminal; `git-eze-cli.exe` is the console program.

## Prove a CI change locally before it ships

On the maintainer's Windows machine: `actionlint .github/workflows/*.yml`; the Windows package with
`bash packaging/package.sh x86_64-pc-windows-msvc <scratch>/dist` stages the programs, then
`packaging/windows/msi.sh` in `docker run ubuntu:26.04` (with `wixl msitools`) packs them, and `msiexec /a <msi>
/qn TARGETDIR=<scratch>` unpacks it without installing; the Linux gate with
`docker build -f ci/Dockerfile .`. aarch64 Linux and macOS are proved only by a real deploy run: say so in the
commit.

Tests meet Windows' and macOS' runners first at a tag, too late to fix it (0.1.6 and 0.1.8 were never published).
What differed there: the Windows runners' temp folder is a short name with a `~` (`RUNNER~1`; run the tests with
`TMP` and `TEMP` in a folder like `t~1`); on macOS select all is Cmd+A (`test_harness::SELECT_ALL`; a scan test refuses a literal key, after 0.1.8 failed on it too), `/bin/sh` is bash 3.2 (interactive, it takes
`$!;` for its history), and a login shell starts with the code 1 left by `/etc/bashrc`.
