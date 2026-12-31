#!/usr/bin/env bash
# Builds one Git-eze release asset on its own platform: `packaging/package.sh <target> <dist>`, run by each
# platform job of .github/workflows/deploy.yml on a native runner (and locally on the same OS). Steps: the
# pinned PDFium (packaging/pdfium.sh), the licence list (ci/licences.py, which rewrites assets/licences.*),
# `cargo build --release`, then pack the programs, PDFium and the
# licences as git-eze-<version>-<target>.tar.gz (Linux, macOS), with <asset>.sha256 holding "<hex>  <asset>"
# beside it. For Windows it stages the files that packaging/windows/msi.sh packs into the .msi.
# Asset names are what src/updates/release.rs looks for (`app_asset`, D14). A test
# (`release::tests::package_script_targets_match_the_updater`) reads the TARGETS line below, so keep it one line.
set -euo pipefail
TARGETS="x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-pc-windows-msvc aarch64-apple-darwin"
t="${1:?target}"
dist="${2:?dist folder}"
case " $TARGETS " in *" $t "*) ;; *) echo "unknown target $t (one of: $TARGETS)" >&2; exit 1 ;; esac

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1 | tr -d '*'; }

mkdir -p "$dist"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
pdfium_lib=$(bash packaging/pdfium.sh "$t" "$work/pdfium")
pdfium_licence="$work/pdfium/LICENSE"

# The list of what this very build compiles in, before build.rs embeds it. Windows has it as `python`, and may
# have a `python3` that only opens the Store, so take the first that runs.
python=""
for p in python3 python; do "$p" -c "" 2>/dev/null && { python=$p; break; }; done
[ -n "$python" ] || { echo "Python 3 is needed for the licence list" >&2; exit 1; }
"$python" ci/licences.py

cargo build --release --locked --target "$t"
out="target/$t/release"
name="git-eze-$version-$t"
case "$t" in
  *windows*)
    # The .msi is packed by wixl, which runs on Linux: stage what goes in it, and deploy.yml's `windows-msi`
    # job runs packaging/windows/msi.sh on it.
    payload="$dist/payload-$t"
    mkdir -p "$payload"
    cp "$out/git-eze.exe" "$out/git-eze-cli.exe" "$pdfium_lib" "$payload/"
    cp "$pdfium_licence" "$payload/LICENSE-pdfium"
    cp assets/licences.txt "$payload/THIRD-PARTY-LICENCES.txt"
    ls -l "$payload"
    exit 0 ;;
  *)
    stage="$work/stage/$name"
    mkdir -p "$stage"
    cp "$out/git-eze" "$out/git-eze-cli" "$pdfium_lib" LICENSE README.md "$stage/"
    cp "$pdfium_licence" "$stage/LICENSE-pdfium"
    cp assets/licences.txt "$stage/THIRD-PARTY-LICENCES.txt"
    tar -C "$work/stage" -czf "$dist/$name.tar.gz" "$name"
    packed=$(tar -tzf "$dist/$name.tar.gz")
    for f in git-eze git-eze-cli "$(basename "$pdfium_lib")" LICENSE-pdfium THIRD-PARTY-LICENCES.txt; do
      grep -qx "$name/$f" <<<"$packed" || { echo "$name.tar.gz lacks $f" >&2; exit 1; }
    done
    asset="$name.tar.gz" ;;
esac
(cd "$dist" && echo "$(sha256 "$asset")  $asset" > "$asset.sha256")
ls -l "$dist"
