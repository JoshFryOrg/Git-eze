# Releasing Git-eze

The maintainer picks every version (maintainer's answer, 2026-12-15). The first release is 0.1.0.

1. On the release branch itself (`next/<version>`, before its pull request into `develop`; maintainer,
   2026-12-16, so a release is two pull requests), set `version` in `Cargo.toml` (run `cargo check` so `Cargo.lock` follows), the same
   `version` in `plugin/git-eze/.claude-plugin/plugin.json`, regenerate the skill (`cargo run --bin git-eze-cli --
   skill render plugin/git-eze/skills/git-eze`; tests fail otherwise), and open a
   pull request into `develop`.
2. Merge `develop` into `main` (a pull request, as every release).
3. On `main`, tag and push: `git tag v0.1.0 && git push origin v0.1.0`. Only the maintainer pushes tags.

The tag starts `.github/workflows/deploy.yml`. One job per platform runs at once, each on its own native runner:
x86_64 Linux (`ubuntu-latest`), aarch64 Linux (`ubuntu-24.04-arm`), Windows x86_64 MSVC (`windows-latest`), Windows arm64 MSVC (`windows-11-arm`) and
macOS Apple silicon (`macos-latest`). Each refuses a tag that is not `v` + the `Cargo.toml` version, runs clippy and
`cargo nextest run --no-fail-fast`, then `packaging/package.sh <target> dist` (a `--release` build, the pinned
PDFium downloaded and its SHA-256 checked, the package), draws a PDF page with the packaged PDFium (Linux and macOS)
or decompiles the built `.msi` and checks its screens, PATH option and `pdfium.dll` (Windows). Only when all four
pass does the `publish` job publish one GitHub release with:

- `git-eze-<version>-x86_64-unknown-linux-gnu.tar.gz`, `git-eze-<version>-aarch64-unknown-linux-gnu.tar.gz` and
  `git-eze-<version>-aarch64-apple-darwin.tar.gz` (the app, `git-eze-cli`, the PDFium library, `LICENSE`,
  `LICENSE-pdfium`, `README.md`). The macOS build is not signed or notarised yet; the release notes say how to open
  it;
- `git-eze-<version>-x86_64-pc-windows-msvc.msi` (built by WiX v5; a per-user install into
  `%LocalAppData%\Programs\Git-eze`, no admin prompt, Start menu shortcut, `pdfium.dll` beside the app; a new
  version replaces the old through the unchanged UpgradeCode; replacing a 0.1.x wixl package is still to be seen
  on a real machine). Interactive setup
  offers "Add git-eze-cli to PATH", checked by default. Uncheck it to opt out, or pass `ADD_CLI_TO_PATH=0` to an
  unattended install. The PATH entry is per-user and MSI removes its segment on uninstall; open a new terminal
  after installation. Every run logs to `%TEMP%\MSI*.LOG`;
- `git-eze-<version>-aarch64-pc-windows-msvc.msi`, the same installer built natively for Windows on Arm, with
  PDFium's arm64 library;
- the same `.msi` again as `git-eze-<version>-x86_64-pc-windows-gnu.msi`, so a 0.1.x app (built for the GNU
  target, whose updater asks for that name) still finds its update. Drop it once no 0.1.x installs remain;
- beside each, `<asset>.sha256` (`<hex>  <asset>`), which the in-app updater checks before installing.

No Intel Mac yet; nothing is code-signed yet (how Windows signing would be added: `decisions/release-pipeline.md`). To rebuild an existing tag, run the workflow by hand
with that tag: it replaces the assets of the release.

To try a package locally, on the same OS as the target: `bash packaging/package.sh <target> <scratch>/dist`. On
Windows that needs WiX 5 on PATH (`dotnet tool install --global wix --version 5.0.2`) and runs in Git Bash.
`docker build -f ci/Dockerfile .` runs the Linux gate from Windows; there is no Linux packaging in Docker any more.

**Checking the installer**: `cargo test --test installer` checks the source (`packaging/windows/git-eze.wxs`): the
options, progress, finished, cancelled and failed screens in the UI sequence, every button's `EndDialog`, the
progress bar's events, `MsiLogging`, the per-user scope and UpgradeCode, the PATH option on by default and its
component condition, and `pdfium.dll` beside the app. To check a built `.msi`, `wix msi decompile <asset>.msi -o
x.wxs` and read it (the deploy job greps for the essentials). Installing, uninstalling and clicking through the
screens still need a person, on a machine (or Windows Sandbox) without the real install.

**Versions** follow [semantic versioning](https://semver.org): `MAJOR.MINOR.PATCH`. Before 1.0, a release that
changes how the app stores settings or behaves in a way users must relearn bumps MINOR (0.1.0 to 0.2.0), anything
else bumps PATCH (0.1.0 to 0.1.1). From 1.0 on, an incompatible change (settings that older versions cannot read,
a removed feature) bumps MAJOR, a new feature MINOR, and a fix only PATCH. A version is never reused: a broken
release is followed by a new one, never by moving its tag.
