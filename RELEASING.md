# Releasing Git-eze

The maintainer picks every version (maintainer's answer, 2026-12-15). The first release is 0.1.0.

1. On the release branch itself (`next/<version>`, before its pull request into `develop`; maintainer,
   2026-12-16, so a release is two pull requests), set `version` in `Cargo.toml` (run `cargo check` so `Cargo.lock` follows), the same
   `version` in `plugin/git-eze/.claude-plugin/plugin.json`, regenerate the skill (`cargo run --bin git-eze-cli --
   skill render plugin/git-eze/skills/git-eze`; tests fail otherwise), and open a
   pull request into `develop`.
2. Merge `develop` into `main` (a pull request, as every release).
3. On `main`, tag and push: `git tag v0.1.0 && git push origin v0.1.0`. Only the maintainer pushes tags.

The tag starts `.github/workflows/deploy.yml`. It first runs the Windows (MSVC) and macOS gates and the
aarch64 and Windows (GNU) cross-lints; only when they pass does the release job on `ubuntu-latest` run. It refuses a tag that is not
`v` + the `Cargo.toml` version, builds in Docker (`packaging/Dockerfile`, which runs `packaging/package.sh`) and
publishes a GitHub release with:

- `git-eze-<version>-x86_64-unknown-linux-gnu.tar.gz` and `git-eze-<version>-aarch64-unknown-linux-gnu.tar.gz`
  (the program, `LICENSE`, `README.md`);
- `git-eze-<version>-x86_64-pc-windows-gnu.msi` (a per-user install into `%LocalAppData%\Programs\Git-eze`, no
  admin prompt, Start menu shortcut; a new version replaces the old). Interactive setup offers
  "Add git-eze-cli to PATH", checked by default. Uncheck it to opt out, or pass `ADD_CLI_TO_PATH=0` to an
  unattended install. The PATH entry is per-user and MSI removes its segment on uninstall; open a new terminal
  after installation;
- beside each, `<asset>.sha256` (`<hex>  <asset>`), which the in-app updater checks before installing.

No macOS assets (there is no Mac to build or check on) and no Windows arm64 yet; nothing is code-signed yet. To
rebuild an existing tag, run the workflow by hand with that tag: it replaces the assets of the release.

**Windows shaders**: gpui compiles its Direct3D shaders with Microsoft's `fxc.exe`, which runs only on Windows, so
the release build compiles them on Linux with vkd3d-shader's `vkd3d-compiler` from the HLSL in the
`gpui_renderer_d3d11` crate that `Cargo.lock` picks (plan D16). A `gpui-kit` bump needs no step by hand; the
compiler is pinned to a commit in `packaging/Dockerfile` (`VKD3D_COMMIT`), moved by hand (`rulebook/dependencies.md`).

To try the build locally (Docker with Linux containers):
`docker build -f packaging/Dockerfile --output type=local,dest=dist .`

**Checking the installer's screens**: `cargo test --test installer` checks the source (`git-eze.wxs` and the
imported tables in `packaging/windows/tables/`): the options, progress, finished, cancelled and failed screens, their
buttons, `MsiLogging` and the PATH option on by default. To check a built `.msi` without a full release, the image
already has msitools: `msiinfo tables dist/<asset>.msi` should list `Dialog`, `Control`, `ControlEvent`,
`InstallUISequence` and `Environment`, and `msiinfo export dist/<asset>.msi InstallUISequence` should show
`DoneDlg -1`, `CancelledDlg -2`, `FailedDlg -3`. Clicking through the installer on Windows still needs a person.

**Versions** follow [semantic versioning](https://semver.org): `MAJOR.MINOR.PATCH`. Before 1.0, a release that
changes how the app stores settings or behaves in a way users must relearn bumps MINOR (0.1.0 to 0.2.0), anything
else bumps PATCH (0.1.0 to 0.1.1). From 1.0 on, an incompatible change (settings that older versions cannot read,
a removed feature) bumps MAJOR, a new feature MINOR, and a fix only PATCH. A version is never reused: a broken
release is followed by a new one, never by moving its tag.
