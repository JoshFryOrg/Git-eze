# Dependencies

Written by agents and can be wrong: the maintainer is the authority.

- **`gpui-kit` is the single UI dependency** (it re-exports `gpui` and `gpui-component`). GPUI is pre-1.0: **move
  the version on purpose, in its own commit, and run the app after** (maintainer's answer D1, 2026-12-14).
  Components and examples: https://github.com/longbridge/gpui-component.
- **Dependabot covers every manifest** (`.github/dependabot.yml`): `cargo` at `/` and `github-actions` at `/`,
  daily, grouped, nothing auto-merges. A new manifest owes an entry in the same change. Reason: nothing fails when
  one is missed; it just goes stale.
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
- **No network crate but `ureq`**, used only for author pictures (see `rulebook/network-and-privacy.md`).
- Version changes that need code changes go in their own commit with the reason in the body.
- **Hand pins Dependabot cannot move** (maintainer's answer D16, 2026-12-15): `VKD3D_COMMIT` in
  `packaging/Dockerfile`, the vkd3d-shader commit whose `vkd3d-compiler` compiles gpui's Direct3D shaders for the
  Windows release on Linux. A commit, not a release, because releases up to 1.19 reject `SV_ClipDistance`, which
  gpui's sprite shaders use; move it to the first release that accepts it once there is one. The full commit id is
  the checksum (the build checks `git rev-parse HEAD` after fetching). Move it on purpose, run the release build
  and launch the Windows exe after. Reason: nothing tells us when it falls behind.
- **The control channel's crates are ones already in the tree** (vetted 2026-12-16, CLI plan D6): `windows-sys`
  0.61 (Windows only: named pipe, security descriptor, token SID), `libc` 0.2 (Unix only: the peer's uid),
  `getrandom` 0.3 (the token), all MIT OR Apache-2.0 and not yanked. No IPC crate was added: `interprocess` would
  have been a new tree for a few hundred lines we test ourselves (the pipe's DACL test included).
- **`flate2`** (MIT OR Apache-2.0, vetted 2026-12-16 at 1.1.11, the latest, not yanked; already in the tree
  through gpui): file previews list a `.tar.gz` by unpacking it as a stream, its contents thrown away and the
  unpacked bytes capped (`app::file_preview::archive::MAX_UNPACKED`). Zip lists need no decompression (our own
  central-directory reader, file-preview D1).
