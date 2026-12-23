#!/usr/bin/env bash
# Downloads the pinned PDFium for one target and checks its SHA-256: `packaging/pdfium.sh <target> <dir>`. Leaves
# the library (pdfium.dll, libpdfium.so or libpdfium.dylib) and LICENSE (every licence in it) in <dir>, and prints
# the library's path. Used by packaging/package.sh for what ships, and by deploy.yml's tests, which draw pages with
# the same library on every platform (GIT_EZE_TEST_PDFIUM).
set -euo pipefail
t="${1:?target}"
out="${2:?folder}"

# PDFium, a hand pin (rulebook/dependencies.md): bblanchon/pdfium-binaries' non-V8 build for each target, with our
# own SHA-256 of each archive (the project publishes none). Move PDFIUM_TAG and every checksum together.
PDFIUM_TAG="chromium/8218"
case "$t" in
  x86_64-unknown-linux-gnu)  pdfium=linux-x64;   pdfium_sha=56a043d7a70a28d990a6dad6a72c84f7587d41c5ed763c830da58e06e3fcbc3b; lib=lib/libpdfium.so ;;
  aarch64-unknown-linux-gnu) pdfium=linux-arm64; pdfium_sha=5acb4dcb2110d5e9fbaea2c8ce2b604418e3ad3a2ca56802a880ae47856d3f4a; lib=lib/libpdfium.so ;;
  x86_64-pc-windows-msvc)    pdfium=win-x64;     pdfium_sha=b2618ee0062c49b784d42457f8ec9a7fa600f2068f3a3da29abed81966eae6ec; lib=bin/pdfium.dll ;;
  aarch64-pc-windows-msvc)   pdfium=win-arm64;   pdfium_sha=72514821b33ee659bbd7715ccfdd8764130045255a3220bf3081b2181d9a16de; lib=bin/pdfium.dll ;;
  aarch64-apple-darwin)      pdfium=mac-arm64;   pdfium_sha=2252fbdd084c6691da6b53629c2c512fcbe04cd20baae1eae3c4fb573e59f18f; lib=lib/libpdfium.dylib ;;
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
[ -f "$work/$lib" ] && [ -f "$work/LICENSE" ] && [ -f "$work/licenses/pdfium.txt" ] \
  || { echo "pdfium-$pdfium.tgz lacks $lib, LICENSE or licenses/pdfium.txt" >&2; exit 1; }
cp "$work/$lib" "$out/"
# LICENSE covers only the project that builds the library: PDFium's own licence and those of the libraries inside
# it are in licenses/, and all of them must reach whoever gets the library.
{
  cat "$work/LICENSE"
  for f in "$work"/licenses/*; do printf '\n\n==== %s ====\n\n' "$(basename "$f")"; cat "$f"; done
} > "$out/LICENSE"
echo "$out/$(basename "$lib")"
