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
PDFIUM_TAG="chromium/8230"
case "$t" in
  x86_64-unknown-linux-gnu)  pdfium=linux-x64;   pdfium_sha=c6574db9540041abed514ec5ab51a764a281b9c36bee764b81397ac39ead63a8; lib=lib/libpdfium.so ;;
  aarch64-unknown-linux-gnu) pdfium=linux-arm64; pdfium_sha=2aa7b6864f8640a3d529ccbb9658c57c43a95eb311e0e6eafcf663dd44ae5842; lib=lib/libpdfium.so ;;
  x86_64-pc-windows-msvc)    pdfium=win-x64;     pdfium_sha=87e9e231c61305fb571cd18e2fa19f9d95a2f3604bd2214a82153da9bfaebdfa; lib=bin/pdfium.dll ;;
  aarch64-pc-windows-msvc)   pdfium=win-arm64;   pdfium_sha=30d2aa5c8f29a75bb3cb4c722c41231b4c81eb0712125f1fc36a19d08e6d5fe9; lib=bin/pdfium.dll ;;
  aarch64-apple-darwin)      pdfium=mac-arm64;   pdfium_sha=ff40366e606f1e8fc60a1bc263794f386ec6ce0c891f714d87f2e7c38e324110; lib=lib/libpdfium.dylib ;;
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
