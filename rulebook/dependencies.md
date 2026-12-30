# Dependencies

Written by agents and can be wrong: the maintainer is the authority.

- **`gpui-kit` is the single UI dependency** (it re-exports `gpui` and `gpui-component`). GPUI is pre-1.0: **move
  the version on purpose, in its own commit, and run the app after** (maintainer's answer D1, 2026-12-14).
  Components and examples: https://github.com/longbridge/gpui-component.
- **Dependabot covers every manifest** (`.github/dependabot.yml`): `cargo` at `/` and `github-actions` at `/`,
  daily, grouped, nothing auto-merges. A new manifest owes an entry in the same change. Reason: nothing fails when
  one is missed; it just goes stale.
- **Every workflow action is pinned by full commit hash, with its exact version in a comment**
  (`uses: actions/checkout@<40-hex> # v7.0.1`); Dependabot's `github-actions` entry moves both (maintainer,
  2026-12-22). Reason: a tag can be moved to other code after it is vetted, and the release job runs with
  `contents: write`.
- **A dependency is vetted before it lands**: maintained, licence compatible with MIT (no copyleft), small
  footprint, latest version. Prefer the standard library or an existing dependency. Reason: every crate is code
  we ship.
- **A `gpui-kit` bump from Dependabot is run and looked at before it is merged**, not merged on green CI alone.
- **Check yank status before adopting a crate**, the whole tree and not just the top crate: query the crates.io API
  (`https://crates.io/api/v1/crates/<name>/versions`, the `yanked` field) for anything new in `cargo tree`.
  Where a program with release binaries does the same job, prefer running it through `Runner` to linking its crate.
  Reason (2026-12-15): `josh-core` could not be built because every version of its dependency `bisync` had been
  yanked (gitoxide issue #2939), which cost a phase; the `josh` program replaced it (maintainer's decision,
  2026-12-15).
- **`clap`** (MIT OR Apache-2.0, vetted 2026-12-16 at 4.6.10) parses the command line, with default features off
  (`std`, `derive`, `help`, `usage`, `error-context`). Its tree is walked for `schema`.
- **gpui-kit's `test-support` is a dev-dependency feature only** (maintainer's request, vetted 2026-12-16 at gpui
  0.3.0 / gpui-kit 1.0.0): it gives tests `TestAppContext`, headless windows and `gpui_kit::test`, so UI tests
  render the real screens. It never reaches a release build (`[dev-dependencies]` only). It added 46 test-only
  crates to `Cargo.lock` (proptest, criterion, postage, env_logger and their trees), all MIT and/or Apache-2.0,
  none yanked.
- **No network crate but `ureq`**, used only for the app's own few HTTPS calls (each named in `rulebook/network-and-privacy.md`).
- **`keyring`** 4.2.0 (vetted 2026-12-22, `ai::hosted::key`) keeps a hosted AI service's key in the system's own store:
  Credential Manager, the macOS Keychain, or the Secret Service over D-Bus. It adds `keyring-core` 1.1.0 and one store
  per system (`windows-native-keyring-store` 1.1.0, `apple-native-keyring-store` 1.0.3,
  `zbus-secret-service-keyring-store` 1.0.1 with `secret-service` 5.2.0), all MIT OR Apache-2.0, none yanked
  (crates.io API). Calling each system's store ourselves would be three sets of code around a secret. The service's own
  Rust kit was not taken: it is a beta, needs a second async runtime and HTTP client, and `ureq` is already here.
- **`saphyr-parser`** (MIT OR Apache-2.0, vetted 2026-12-29 at 0.5.0, the latest, not yanked) reads the YAML of a CI file,
  to know which values a run asks for (`forge::dispatch::yaml`). It adds one crate: `arraydeque` 0.5.1 and `thiserror` 2
  were already here. Only its event parser: the file is someone else's, so the size, depth and alias limits are ours.
  Not taken: `saphyr` and `yaml-rust2` (more crates, and they copy aliases without a limit), `serde_yaml` and its
  forks (unmaintained, and they turn words into types). gh and glab have no command that lists a workflow's inputs.
- Version changes that need code changes go in their own commit with the reason in the body.
- **Latest packages where we can** (maintainer, 2026-12-21), even when the UI kit asks for an older release
  of something we use too.
- **`alacritty_terminal`** (Apache-2.0, vetted 2026-12-22 at 0.26.0, the latest, not yanked; maintained by the
  Alacritty project) is the built-in terminal's emulator and pseudoterminal, ConPTY on Windows. Default features off.
  Its tree added `vte` 0.15.0 (Apache-2.0 OR MIT), `cursor-icon` 1.2.0 (MIT OR Apache-2.0 OR Zlib), `home` 0.5.12,
  `signal-hook` and `miow` 0.6.1 (MIT OR Apache-2.0), `rustix-openpty` 0.2.0 (Apache-2.0 WITH LLVM-exception OR
  Apache-2.0 OR MIT) and a second `windows-sys`, 0.59 (MIT OR Apache-2.0), all checked on crates.io, none yanked.
  `unicode-width` and `polling` are named in `Cargo.toml` for the types it shares with us and were in the tree.
  The release program grew by 0.8 MB (58.05 to 58.85 MB on Windows, before 0.1.6's cuts).
  Terminal crates under GPL or AGPL (some editors publish theirs) are never used, copied or read. A
  bump is run and looked at like a `gpui-kit` one: `git-eze-terminal` lists what to re-check.
- **Hand pins Dependabot cannot move.** Reason: nothing tells us when they fall behind; `cleanup` reviews them.
  - **two-face 0.5.3** (`vendor/two-face`, `[patch.crates-io]` in `Cargo.toml`; maintainer, 2026-12-21): the
    crates.io release copied unchanged except its version, renumbered `0.4.99+upstream.0.5.3` so gpui-kit, which
    asks for 0.4, builds against it too (Cargo patches only within a dependency's range). One grammar pack, the
    same colours in diffs and the editor. `ci/licences.py` names the real release. To move it: copy the new
    release from `~/.cargo/registry/src/*/two-face-<v>` over `vendor/two-face`, keep the version line's form,
    `cargo update -p two-face`, run the gate and the app. Drop the patch, the folder and the Dependabot ignore
    when gpui-kit asks for 0.5 or later.
  - **PDFium** (`PDFIUM_TAG` and one SHA-256 per target in `packaging/pdfium.sh`; `decisions/file-preview.md` D2, vetted
    2026-12-16): bblanchon/pdfium-binaries `chromium/8230` (2026-12-23), its non-V8 builds (no JavaScript engine).
    Build scripts MIT; PDFium BSD-3-Clause with Apache-2.0 parts. The archive's `LICENSE` is only the build
    scripts': `pdfium.sh` joins it with every file in `licenses/` into the one that ships beside the library. The
    project publishes no checksum files, so the pin holds our own, which matched GitHub's recorded asset digests:
    `pdfium-linux-x64.tgz` c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8,
    `pdfium-linux-arm64.tgz` 2aa7b6864f8640a3d529ccbb9658c57c43a95eb311e0e6eafcf663dd44ae5842,
    `pdfium-win-x64.tgz` 87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa,
    `pdfium-mac-arm64.tgz` ff40366e606f1e8fc60a1bc263794f386ec6ce0c891f714d87f2e7c38e324110.
    Move the tag and all four together (`gh release view -R bblanchon/pdfium-binaries --json assets` shows the
    digests; download and `sha256sum` to confirm), and keep `pdfium-render`'s `pdfium_*` API feature at or below it.
  - **wixl and msitools 0.106** (GNOME msitools, LGPL-2.1, free; `deploy.yml`'s `windows-msi` job installs
    Ubuntu 26.04 LTS's `wixl msitools` in an `ubuntu:26.04` container; 2026-12-17): build and check the Windows
    `.msi` (`packaging/windows/msi.sh`); a build tool, nothing of it ships. Chosen over WiX because the maintainer
    wants no tool that is out of support, an old major version, or paid: WiX 5 gets no more fixes and WiX 6 and 7
    come under the Open Source Maintenance Fee EULA (decisions/release-pipeline.md D1). Moves with the Ubuntu LTS:
    a newer msitools comes with the next LTS image. wixl writes x86 and x64 packages only, so the arm64 `.msi` is
    labelled x64 (Windows 11 on Arm installs it; the programs inside are arm64).
- **The control channel's crates are ones already in the tree** (vetted 2026-12-16, CLI plan D6): `windows-sys`
  0.61 (Windows only: named pipe, security descriptor, token SID), `libc` 0.2 (Unix only: the peer's uid),
  `getrandom` 0.3 (the token), all MIT OR Apache-2.0 and not yanked. No IPC crate was added: `interprocess` would
  have been a new tree for a few hundred lines we test ourselves (the pipe's DACL test included).
- **`raw-window-handle` 0.6** (Windows only; MIT OR Apache-2.0 OR Zlib, vetted 2026-12-22 at 0.6.2, not yanked) names the
  type gpui returns for a window's handle, to move the dragged tab's picture; already in the tree through gpui.
- **`jiff`** (Unlicense OR MIT, vetted 2026-12-30 at 1.1.1, not yanked; already in the tree through gpui-kit) knows this
  computer's time zone, for a commit's exact date on hover (`app::time::exact`). Nothing in std does.
- **`ttf-parser`** (MIT OR Apache-2.0, vetted 2026-12-22 at 0.25.1, the latest, not yanked; already in the tree
  through gpui) reads a changed font's names and outlines for file previews. Safe code only, no table copied; what it
  does not bound (glyphs made of glyphs) `app::file_preview::font` does, with a deadline.
- **`pdfium-render`** (MIT OR Apache-2.0, vetted 2026-12-16 at 0.9.7, the latest, not yanked) draws PDF pages in
  file previews from the PDFium library beside the executable, bound at run time (`bind_to_library`), so a build
  without the library still runs. Default features off; `pdfium_latest` (the 8179 API) and `thread_safe` only, no
  `image` feature (pages become BMP bytes in `app::file_preview::pdf_render`). Its tree added five crates, all
  checked on crates.io, none yanked: `maybe-owned` 0.3.4, `utf16string` 0.2.0 (MIT OR Apache-2.0), `vecmath`
  1.0.0, `piston-float` 1.0.1 (MIT), and `console_log` 1.1.0 (MIT/Apache-2.0, wasm only, never built here).
  `libloading`, `bytemuck`, `bitflags` were already in the tree.
- **Video playback uses each OS's own media framework, and no decoder ships with the app** (maintainer,
  2026-12-17: "full playback, with no bundled decoder that needs licensing"). The crates only call the OS
  (vetted 2026-12-17, none yanked): `windows` and `windows-core` 0.101 (MIT OR Apache-2.0, Microsoft; Media
  Foundation's Media Engine and WIC on Windows). They were held at 0.62, the copy gpui's accessibility layer
  brings, until the maintainer took Dependabot's bump for 0.1.4 (2026-12-18); the tree now builds both 0.62
  and 0.101. `libloading` 0.9 (ISC; Linux opens GStreamer at run time; `pdfium-render` still brings 0.8, so
  both are built); on macOS `objc2` 0.6, `objc2-foundation`, `objc2-core-foundation`,
  `objc2-core-video` 0.3 and `dispatch2` 0.3 (in the tree through gpui) plus `objc2-av-foundation` 0.3.2 and
  `objc2-core-media` 0.3.2 (new; Zlib OR Apache-2.0 OR MIT, same author as objc2); `image` 0.25 with no formats
  (MIT OR Apache-2.0, in the tree through gpui; gpui's `RenderImage` takes its frames). Never add `ffmpeg`,
  `gstreamer-rs` (links GStreamer at build time, so the app would not start without it) or a codec crate.
- **`flate2`** (MIT OR Apache-2.0, vetted 2026-12-16 at 1.1.11, the latest, not yanked; already in the tree
  through gpui): file previews list a `.tar.gz` by unpacking it as a stream, its contents thrown away and the
  unpacked bytes capped (`app::file_preview::archive::MAX_UNPACKED`). Zip lists need no decompression (our own
  central-directory reader, file-preview D1).
