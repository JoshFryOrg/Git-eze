#!/usr/bin/env bash
# Downloads the pinned PDFium for one target and checks its SHA-256: `packaging/pdfium.sh <target> <dir>`. Leaves
# the library (pdfium.dll, libpdfium.so or libpdfium.dylib) and its LICENSE in <dir>, and prints the library's
# path. Used by packaging/package.sh for what ships, and by deploy.yml's tests, which draw pages with the same
# library on every platform (GIT_EZE_TEST_PDFIUM).
set -euo pipefail
t="${1:?target}"
out="${2:?folder}"

# PDFium, a hand pin (rulebook/dependencies.md): bblanchon/pdfium-binaries' non-V8 build for each target, with our
# own SHA-256 of each archive (the project publishes none). Move PDFIUM_TAG and every checksum together.
PDFIUM_TAG="chromium/8206"
case "$t" in
  x86_64-unknown-linux-gnu)  pdfium=linux-x64;   pdfium_sha=d9a0530e58ba813240eb699ad47c1c699e4dd6f967941b4a76ca1e9e61f38d89; lib=lib/libpdfium.so ;;
  aarch64-unknown-linux-gnu) pdfium=linux-arm64; pdfium_sha=f45c3e58b3d1a478533ac19fd8a508e19c6bb847a98de6b320c0e51b14628971; lib=lib/libpdfium.so ;;
  x86_64-pc-windows-msvc)    pdfium=win-x64;     pdfium_sha=6b24b1d1247e2471ef90042546ec8500bffc3d6948b03c367bc148e87dd45489; lib=bin/pdfium.dll ;;
  aarch64-pc-windows-msvc)   pdfium=win-arm64;   pdfium_sha=3cc5480ae11832940b54d974b7f1030fb42503361ae8d9ffd235673d3c6cf93d; lib=bin/pdfium.dll ;;
  aarch64-apple-darwin)      pdfium=mac-arm64;   pdfium_sha=ff8b91a67548f723170700a4b6ca68d4facf40c12996b503f33b7a8b440fbc45; lib=lib/libpdfium.dylib ;;
  *) echo "no PDFium pinned for $t" >&2; exit 1 ;;
esac

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1 | tr -d '*'; }

mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
curl -sSLf --retry 3 -o "$work/pdfium.tgz" \
  "https://github.com/bblanchon/pdfium-binaries/releases/download/${PDFIUM_TAG/\//%2F}/pdfium-$pdfium.tgz"
got=$(sha256 "$work/pdfium.tgz")
[ "$got" = "$pdfium_sha" ] || { echo "pdfium-$pdfium.tgz: SHA-256 $got, expected $pdfium_sha" >&2; exit 1; }
tar -xzf "$work/pdfium.tgz" -C "$work"
[ -f "$work/$lib" ] && [ -f "$work/LICENSE" ] || { echo "pdfium-$pdfium.tgz lacks $lib or LICENSE" >&2; exit 1; }
cp "$work/$lib" "$work/LICENSE" "$out/"
echo "$out/$(basename "$lib")"
