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
- **No network crate but `ureq`**, used only for author pictures (see `rulebook/network-and-privacy.md`).
- Version changes that need code changes go in their own commit with the reason in the body.
- **Hand pins Dependabot cannot move** (maintainer's answer D16, 2026-12-15): `VKD3D_COMMIT` in
  `packaging/Dockerfile`, the vkd3d-shader commit whose `vkd3d-compiler` compiles gpui's Direct3D shaders for the
  Windows release on Linux. A commit, not a release, because releases up to 1.19 reject `SV_ClipDistance`, which
  gpui's sprite shaders use; move it to the first release that accepts it once there is one. The full commit id is
  the checksum (the build checks `git rev-parse HEAD` after fetching). Move it on purpose, run the release build
  and launch the Windows exe after. Reason: nothing tells us when it falls behind.
