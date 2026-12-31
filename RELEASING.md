# Releasing Git-eze

The maintainer picks every version (maintainer's answer, 2026-12-15). The first release is 0.1.0.

**The first pull request merged into `develop` after a release bumps the version** (maintainer, 2026-12-31), whatever
else it holds, so `develop` never carries a version that is already out. It does step 1; a Dependabot pull request
cannot, so then the next one does. Later pull requests leave the version alone, and only the README pictures are
taken again before the release if a pictured screen changed.

1. On that branch (named `next/<version>`, before its pull request into `develop`, when it is only the release; maintainer,
   2026-12-16, so a release is two pull requests), set `version` in `Cargo.toml` (run `cargo check` so `Cargo.lock` follows), the same
   `version` in `plugin/git-eze/.claude-plugin/plugin.json`, regenerate the skill (`cargo run --bin git-eze-cli --
   skill render plugin/git-eze/skills/git-eze`; tests fail otherwise), refresh the README pictures
   (`pwsh ci/readme/capture.ps1` on Windows; look at each before committing), and open a
   pull request into `develop`.
2. Merge `develop` into `main` (a pull request, as every release).
   The licence list in About needs no step: the release build makes it (`packaging/package.sh`; maintainer,
   2026-12-31).
3. On `main`, tag and push: `git tag v0.1.0 && git push origin v0.1.0`. Only the maintainer pushes tags.

The tag starts `.github/workflows/deploy.yml`. Three jobs per platform (lint, test, build) run at once,
each on its own native runner:
x86_64 Linux (`ubuntu-latest`), aarch64 Linux (`ubuntu-24.04-arm`), Windows x86_64 MSVC (`windows-latest`), Windows arm64 MSVC (`windows-11-arm`) and
macOS Apple silicon (`macos-latest`). Each refuses a tag that is not `v` + the `Cargo.toml` version. Lint is
clippy; test is `cargo nextest run --no-fail-fast` with the pinned PDFium, so PDF pages are really drawn; build is
`packaging/package.sh <target> dist` (a `--release` build, the same PDFium with its SHA-256 checked, the package and
its contents). A further job packs each Windows `.msi` and checks its tables. Only when every one passes does the `publish` job publish one GitHub release with:

- `git-eze-<version>-x86_64-unknown-linux-gnu.tar.gz`, `git-eze-<version>-aarch64-unknown-linux-gnu.tar.gz` and
  `git-eze-<version>-aarch64-apple-darwin.tar.gz` (the app, `git-eze-cli`, the PDFium library, `LICENSE`,
  `LICENSE-pdfium`, `README.md`). The macOS build is not signed or notarised yet; the release notes say how to open
  it;
- `git-eze-<version>-x86_64-pc-windows-msvc.msi` (packed by wixl from msitools on Linux; a per-user install into
  `%LocalAppData%\Programs\Git-eze`, no admin prompt, Start menu shortcut, `pdfium.dll` beside the app; a new
  version replaces the old through the unchanged UpgradeCode; replacing an older install is still to be seen on a
  real machine). Its screens carry the app's
  header; an update from inside the app shows them too, without the PATH question (`GITEZE_UPDATE=1`), and the last
  screen has "Launch Git-eze" ticked. Interactive setup
  offers "Add git-eze-cli to PATH", checked by default. Uncheck it to opt out, or pass `ADD_CLI_TO_PATH=0` to an
  unattended install. The PATH entry is per-user and MSI removes its segment on uninstall; open a new terminal
  after installation. Every run logs to `%TEMP%\MSI*.LOG`;
- `git-eze-<version>-aarch64-pc-windows-msvc.msi`, the same installer with programs built natively for Windows on
  Arm and PDFium's arm64 library (the package itself is labelled x64, which Windows 11 on Arm installs);
- beside each, `<asset>.sha256` (`<hex>  <asset>`), which the in-app updater checks before installing.

No Intel Mac yet; the Windows programs and installers are signed once signing is set up (below), nothing else is. To rebuild an existing tag, run the workflow by hand
from that tag, with that tag as its input (an older tag lacks scripts the newest workflow calls): it replaces the assets of the release.

## Signing the Windows installer

Without a signature Windows warns "unknown publisher" when the installer is opened. The deploy workflow signs with
Azure Artifact Signing (about $10 a month; `decisions/release-pipeline.md` D3) as soon as these are in place; until
then its two signing jobs are skipped. Only the maintainer can do these steps, once:

1. In the Azure portal, register the `Microsoft.CodeSigning` resource provider and create an **Artifact Signing
   account** (Basic). Note its region's endpoint, such as `https://weu.codesigning.azure.net`.
2. Give yourself the **Artifact Signing Identity Verifier** role on it, then request a **Public** identity validation
   for the organisation. Microsoft checks it in 1 to 30 business days. Organisations in the UK, EU, US and a few more
   countries can have one; a person only in the US or Canada.
3. Create a **Public Trust** certificate profile on that identity.
4. In Entra ID, register an application (no secret). Under Federated credentials add one for GitHub Actions with the
   subject `<prefix>:environment:signing`, where `<prefix>` is what
   `gh api repos/{owner}/{repo}/actions/oidc/customization/sub --jq .sub_claim_prefix` prints. Give the application
   the **Artifact Signing Certificate Profile Signer** role on the certificate profile.
5. In the GitHub repository's settings, make an **environment** named `signing` that only `v*` tags may use, and set
   five repository **variables** (none is a secret): `SIGNING_ENDPOINT`, `SIGNING_PROFILE`, `SIGNING_CLIENT_ID`,
   `SIGNING_TENANT_ID`, and last `SIGNING_ACCOUNT`, which turns signing on.

The next tag is signed. A failed signature stops the release rather than publishing it unsigned; to go back, delete
`SIGNING_ACCOUNT`. A new publisher can still see SmartScreen's warning until enough people have installed it.

To try a package locally, on the same OS as the target: `bash packaging/package.sh <target> <scratch>/dist`. On
Windows it stages the programs; pack them with `packaging/windows/msi.sh <target> <dist>/payload-<target> <dist>` in
an `ubuntu:26.04` container with `wixl msitools` installed.
`docker build -f ci/Dockerfile .` runs the Linux gate from Windows; there is no Linux packaging in Docker any more.

**Checking the installer**: `cargo test --test installer` checks the source (`packaging/windows/git-eze.wxs`): the
options, progress, finished, cancelled and failed screens in the UI sequence, their header pictures, the launch box, every button's `EndDialog`, the
progress bar's events, `MsiLogging`, the per-user scope and UpgradeCode, the PATH option on by default and its
component condition, and `pdfium.dll` beside the app. `msi.sh` checks every built `.msi`'s tables (`msiinfo
export`), and `msiexec /a <asset>.msi /qn TARGETDIR=<folder>` unpacks one without installing it. Installing, uninstalling and clicking through the
screens still need a person, on a machine (or Windows Sandbox) without the real install.

**Versions** follow [semantic versioning](https://semver.org): `MAJOR.MINOR.PATCH`. Before 1.0, a release that
changes how the app stores settings or behaves in a way users must relearn bumps MINOR (0.1.0 to 0.2.0), anything
else bumps PATCH (0.1.0 to 0.1.1). From 1.0 on, an incompatible change (settings that older versions cannot read,
a removed feature) bumps MAJOR, a new feature MINOR, and a fix only PATCH. A version is never reused: a broken
release is followed by a new one, never by moving its tag.
