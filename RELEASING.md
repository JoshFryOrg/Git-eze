# Releasing RustyGit

The maintainer picks every version (maintainer's answer, 2026-12-15). The first release is 0.1.0.

1. On a branch from `develop`, set `version` in `Cargo.toml` (run `cargo check` so `Cargo.lock` follows) and open a
   pull request into `develop`.
2. Merge `develop` into `main` (a pull request, as every release).
3. On `main`, tag and push: `git tag v0.1.0 && git push origin v0.1.0`. Only the maintainer pushes tags.

The tag starts `.github/workflows/release.yml` on the org's self-hosted Linux runner. It refuses a tag that is not
`v` + the `Cargo.toml` version, builds in Docker (`packaging/Dockerfile`, which runs `packaging/package.sh`) and
publishes a GitHub release with:

- `rustygit-<version>-x86_64-unknown-linux-gnu.tar.gz` and `rustygit-<version>-aarch64-unknown-linux-gnu.tar.gz`
  (the program, `LICENSE`, `README.md`);
- `rustygit-<version>-x86_64-pc-windows-gnu.msi` (a per-user install into `%LocalAppData%\Programs\RustyGit`, no
  admin prompt, Start menu shortcut; a new version replaces the old);
- beside each, `<asset>.sha256` (`<hex>  <asset>`), which the in-app updater checks before installing.

No macOS assets (there is no Mac to build or check on) and no Windows arm64 yet; nothing is code-signed yet. To
rebuild an existing tag, run the workflow by hand with that tag: it replaces the assets of the release.

**After a `gpui-kit` bump that moves `gpui_renderer_d3d11`**, the release build stops until the Windows shaders
are refreshed: gpui compiles them with Microsoft's `fxc.exe`, which runs only on Windows, so the Linux runner takes
them precompiled from `packaging/windows/shaders`. On Windows run `cargo build --release`, copy the 16 `.cso` files
from `target/release/build/gpui_renderer_d3d11/<hash>/out/` into that folder and write the new version into its
`gpui_renderer_d3d11.version` (plan D16).

To try the build locally (Docker with Linux containers):
`docker build -f packaging/Dockerfile --output type=local,dest=dist .`

**Versions** follow [semantic versioning](https://semver.org): `MAJOR.MINOR.PATCH`. Before 1.0, a release that
changes how the app stores settings or behaves in a way users must relearn bumps MINOR (0.1.0 to 0.2.0), anything
else bumps PATCH (0.1.0 to 0.1.1). From 1.0 on, an incompatible change (settings that older versions cannot read,
a removed feature) bumps MAJOR, a new feature MINOR, and a fix only PATCH. A version is never reused: a broken
release is followed by a new one, never by moving its tag.
