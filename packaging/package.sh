#!/bin/sh
# Builds RustyGit's release assets into $1 (run by packaging/Dockerfile, inside the build image).
# Asset names are what src/updates/release.rs looks for (`rustygit_asset`, D14):
#   rustygit-<version>-<target>.tar.gz (Linux) / .msi (Windows), and beside each <asset>.sha256 holding
#   "<hex>  <asset>". A test (`release::tests::package_script_targets_match_the_updater`) reads the TARGETS
#   line below, so keep it one line.
set -eu
TARGETS="x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-gnu"
dist="$1"
mkdir -p "$dist"
version=$(cargo metadata --no-deps --format-version 1 | sed -n 's/.*"name":"rustygit","version":"\([^"]*\)".*/\1/p')
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
# gpui compiles its Direct3D shaders with Microsoft's fxc.exe, which runs only on Windows; a cross build takes them
# precompiled from GPUI_SHADERS_DIR. packaging/windows/shaders holds the release (/O3) .cso files of the
# gpui_renderer_d3d11 version named in its .version file, copied from a Windows `cargo build --release`
# (target/release/build/gpui_renderer_d3d11/<hash>/out). A gpui bump that moves that crate fails here until they
# are refreshed (RELEASING.md).
shaders=packaging/windows/shaders
want=$(cat "$shaders/gpui_renderer_d3d11.version")
have=$(sed -n '/^name = "gpui_renderer_d3d11"$/{n;s/^version = "\(.*\)"$/\1/p;}' Cargo.lock)
if [ "$want" != "$have" ]; then
  echo "packaging/windows/shaders are for gpui_renderer_d3d11 $want but Cargo.lock has $have: refresh them" >&2
  exit 1
fi
export GPUI_SHADERS_DIR="$PWD/$shaders"
for t in $TARGETS; do
  echo "== $t"
  cargo build --release --locked --target "$t"
  name="rustygit-$version-$t"
  case "$t" in
    *windows*)
      wixl -v -a x64 -D Version="$version" -D Exe="target/$t/release/rustygit.exe" -D License=LICENSE \
        -o "$dist/$name.msi" packaging/windows/rustygit.wxs
      asset="$name.msi" ;;
    *)
      stage=$(mktemp -d)
      mkdir "$stage/$name"
      cp "target/$t/release/rustygit" LICENSE README.md "$stage/$name/"
      tar -C "$stage" -czf "$dist/$name.tar.gz" "$name"
      rm -rf "$stage"
      asset="$name.tar.gz" ;;
  esac
  (cd "$dist" && sha256sum "$asset" > "$asset.sha256")
done
ls -l "$dist"
