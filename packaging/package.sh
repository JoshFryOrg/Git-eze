#!/usr/bin/env bash
# Builds one Git-eze release asset on its own platform: `packaging/package.sh <target> <dist>`, run by each
# platform job of .github/workflows/deploy.yml on a native runner (and locally on the same OS). Steps: download
# the pinned PDFium and check its SHA-256, `cargo build --release`, then pack the programs, PDFium and the
# licences as git-eze-<version>-<target>.tar.gz (Linux, macOS) or .msi (Windows, WiX v5), and beside it
# <asset>.sha256 holding "<hex>  <asset>".
# Asset names are what src/updates/release.rs looks for (`app_asset`, D14). A test
# (`release::tests::package_script_targets_match_the_updater`) reads the TARGETS line below, so keep it one line.
set -euo pipefail
TARGETS="x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-msvc aarch64-pc-windows-msvc aarch64-apple-darwin"
t="${1:?target}"
dist="${2:?dist folder}"
case " $TARGETS " in *" $t "*) ;; *) echo "unknown target $t (one of: $TARGETS)" >&2; exit 1 ;; esac

# PDFium, a hand pin (rulebook/dependencies.md): bblanchon/pdfium-binaries' non-V8 build for each target, with our
# own SHA-256 of each archive (the project publishes none). Move PDFIUM_TAG and every checksum together.
PDFIUM_TAG="chromium/8206"
case "$t" in
  x86_64-unknown-linux-gnu)  pdfium=linux-x64;   pdfium_sha=d9a0530e58ba813240eb699ad47c1c699e4dd6f967941b4a76ca1e9e61f38d89; lib=lib/libpdfium.so ;;
  aarch64-unknown-linux-gnu) pdfium=linux-arm64; pdfium_sha=f45c3e58b3d1a478533ac19fd8a508e19c6bb847a98de6b320c0e51b14628971; lib=lib/libpdfium.so ;;
  x86_64-pc-windows-msvc)    pdfium=win-x64;     pdfium_sha=6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489; lib=bin/pdfium.dll ;;
  aarch64-pc-windows-msvc)   pdfium=win-arm64;   pdfium_sha=3cc5480ae11832940b54d974b7f1030fb42503361ae8d9ffd235673d3c6cf93d; lib=bin/pdfium.dll ;;
  aarch64-apple-darwin)      pdfium=mac-arm64;   pdfium_sha=ff8b91a67548f723170700a4b6ca68d4facf40c12996b503f33b7a8b440fbc45; lib=lib/libpdfium.dylib ;;
esac

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1 | tr -d '*'; }

mkdir -p "$dist"
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -sSLf --retry 3 -o "$work/pdfium.tgz" \
  "https://github.com/bblanchon/pdfium-binaries/releases/download/${PDFIUM_TAG/\//%2F}/pdfium-$pdfium.tgz"
got=$(sha256 "$work/pdfium.tgz")
[ "$got" = "$pdfium_sha" ] || { echo "pdfium-$pdfium.tgz: SHA-256 $got, expected $pdfium_sha" >&2; exit 1; }
mkdir "$work/pdfium"
tar -xzf "$work/pdfium.tgz" -C "$work/pdfium"
pdfium_lib="$work/pdfium/$lib"
pdfium_licence="$work/pdfium/LICENSE"
[ -f "$pdfium_lib" ] && [ -f "$pdfium_licence" ] || { echo "pdfium-$pdfium.tgz lacks $lib or LICENSE" >&2; exit 1; }

cargo build --release --locked --target "$t"
out="target/$t/release"
name="git-eze-$version-$t"
case "$t" in
  *windows*)
    # WiX v5 (`dotnet tool install --global wix --version 5.0.2`); no extensions: the screens are our own, in
    # git-eze.wxs.
    wix build -arch "$([ "${t%%-*}" = aarch64 ] && echo arm64 || echo x64)" -d Version="$version" -d Exe="$out/git-eze.exe" -d CliExe="$out/git-eze-cli.exe" \
      -d License=LICENSE -d Pdfium="$pdfium_lib" -d PdfiumLicense="$pdfium_licence" \
      -o "$dist/$name.msi" packaging/windows/git-eze.wxs
    rm -f "$dist/$name.wixpdb"
    asset="$name.msi" ;;
  *)
    stage="$work/stage/$name"
    mkdir -p "$stage"
    cp "$out/git-eze" "$out/git-eze-cli" "$pdfium_lib" LICENSE README.md "$stage/"
    cp "$pdfium_licence" "$stage/LICENSE-pdfium"
    cp assets/licences.txt "$stage/THIRD-PARTY-LICENCES.txt"
    tar -C "$work/stage" -czf "$dist/$name.tar.gz" "$name"
    asset="$name.tar.gz" ;;
esac
(cd "$dist" && echo "$(sha256 "$asset")  $asset" > "$asset.sha256")
ls -l "$dist"
