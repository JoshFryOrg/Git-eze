---
area: ci-and-release
---

# Building every release on its own platform

The deploy moved to native runners in 0.1.2 (maintainer, 2026-12-16); rules in `rulebook/project-and-stack.md`,
reasoning in the `git-eze-ci-and-release` skill. Two choices were made while building it and need confirming.

## Decisions

### D1. Which version of the Windows installer tool should we use?

status: answered

**Evidence:** WiX v6 and v7 come under the Open Source Maintenance Fee EULA: a fee for revenue-making use, and from
v7 every command refuses to run until the EULA is accepted (https://docs.firegiant.com/wix/osmf/). WiX 5.0.2 has no
such terms. 5.0.2 built our installer cleanly on this machine (2026-12-16); nothing of WiX ships inside it.

- **A. Stay on WiX 5 (recommended, as built).** Example: `deploy.yml` installs `wix` 5.0.2; no fee, no EULA step.
  Drawback: v5 gets no more fixes; a future Windows change might need v6+.
- **B. Move to WiX 6 or 7 and pay or accept the fee terms.** Example: the newest tool, supported. Drawback: a
  licence decision for the company, and a EULA step in CI from v7.

**Recommendation:** A, because the installer uses nothing newer and it avoids a licence question.

**Answer:** neither: wixl (maintainer, 2026-12-17: "wixl should be fine ... We don't want to be using something out
of support, old major version where possible, or paid"). msitools 0.106, the current release, from Ubuntu 26.04
LTS, packs the `.msi` in a Linux job; it now reads our own screens, the PATH entry and component conditions, which
the 0.101 used for 0.1.0 could not (no more hand-imported tables). Proved 2026-12-17: built from the real programs,
every table checked, and unpacked by `msiexec /a`.

### D2. Should 0.1.0 installs on Windows update themselves to 0.1.2?

status: answered

**Evidence:** 0.1.0 was built for the GNU target, so its updater asks for `git-eze-<v>-x86_64-pc-windows-gnu.msi`
(`updates::release::app_target` before this change). From 0.1.2 the Windows build is MSVC and its installer is named
`...-x86_64-pc-windows-msvc.msi`. Without a bridge, 0.1.0 would say "no update for this computer".

- **A. Publish the same installer under the old name too (recommended, as built).** Example: the 0.1.2 release has
  both `...-windows-msvc.msi` and `...-windows-gnu.msi` (identical, each with its `.sha256`); a 0.1.0 app updates
  as before, and the unchanged UpgradeCode replaces it. Drawback: one duplicate download on the release page until
  it is dropped.
- **B. Only the new name.** Example: 0.1.0 users download 0.1.2 by hand once. Drawback: they are not told an update
  exists.

**Recommendation:** A, because nobody on 0.1.0 is left behind, and it is one line to remove later.

**Answer:** B, only the new name (maintainer, 2026-12-17): from 0.1.3 the release has no `...-windows-gnu.msi`; a 0.1.0
Windows install is updated by hand once.

### D3. How would Git-eze's Windows installer be signed?

status: answered

**Evidence:** an unsigned `.msi` makes SmartScreen warn "unknown publisher". Signing adds one step to the Windows
deploy jobs: sign `git-eze.exe` and `git-eze-cli.exe`, build the `.msi`, sign the `.msi`.

- **A. Azure Trusted Signing.** Example: about $10 a month; Microsoft checks the publisher's identity once, then
  `azure/trusted-signing-action` signs in CI with no certificate file kept anywhere. Drawback: identity check, and
  individuals only in some regions.
- **B. An OV or EV certificate from a certificate authority.** Example: about $200-600 a year; the key lives on a
  hardware token or the authority's cloud HSM, which CI calls. Drawback: cost, and the HSM tooling.
- **C. SignPath.io's free open-source plan.** Example: apply once; CI hands the files to SignPath to sign.
  Drawback: approval and their release rules.

**Recommendation:** A, the cheapest and simplest when signing starts.

**Answer:** not now (2026-12-17). Then, asked again for everything left for later, "Get it all done now" (maintainer,
2026-12-28): A is built, as the recommendation, and off until the account exists (`RELEASING.md`, "Signing the Windows
installer"). The service is now named Azure Artifact Signing. Choosing B or C instead changes only the two signing jobs.
