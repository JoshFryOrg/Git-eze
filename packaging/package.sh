#!/bin/sh
# Builds Git-eze's release assets into $1 (run by packaging/Dockerfile, inside the build image).
# Asset names are what src/updates/release.rs looks for (`app_asset`, D14; it also accepts the old rustygit- names):
#   git-eze-<version>-<target>.tar.gz (Linux) / .msi (Windows), and beside each <asset>.sha256 holding
#   "<hex>  <asset>". A test (`release::tests::package_script_targets_match_the_updater`) reads the TARGETS
#   line below, so keep it one line.
set -eu
TARGETS="x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-gnu"
dist="$1"
mkdir -p "$dist"
version=$(cargo metadata --no-deps --format-version 1 | sed -n 's/.*"name":"git-eze","version":"\([^"]*\)".*/\1/p')
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
# gpui compiles its Direct3D shaders with Microsoft's fxc.exe, which runs only on Windows; a cross build takes them
# precompiled from GPUI_SHADERS_DIR. They are compiled here from the HLSL in the gpui_renderer_d3d11 crate that
# Cargo.lock picks, with vkd3d-compiler (packaging/Dockerfile), using the module list and profile from that crate's
# own build.rs, so a gpui bump needs no step by hand; a build.rs that changes shape stops the build (plan D16).
cargo fetch --locked
d3d=$(cargo metadata --locked --format-version 1 | grep -o '"manifest_path":"[^"]*/gpui_renderer_d3d11-[^"/]*/Cargo.toml"' | head -n 1 | sed 's/.*:"//; s|/Cargo.toml"||')
[ -f "$d3d/src/shaders.hlsl" ] || { echo "gpui_renderer_d3d11 source not found ($d3d)" >&2; exit 1; }
grep -q '"{file_suffix}_4_1"' "$d3d/build.rs" || { echo "gpui_renderer_d3d11 build.rs no longer uses *_4_1 profiles" >&2; exit 1; }
grep -q '("vertex", "vs"), ("fragment", "ps")' "$d3d/build.rs" || { echo "gpui_renderer_d3d11 build.rs changed its stages" >&2; exit 1; }
modules=$(sed -n '/^const SHADER_MODULES/,/^];/p' "$d3d/build.rs" | grep -o '"[a-z_]*"' | tr -d '"')
[ -n "$modules" ] || { echo "no SHADER_MODULES in gpui_renderer_d3d11 build.rs" >&2; exit 1; }
shaders=/tmp/gpui-shaders && rm -rf "$shaders" && mkdir -p "$shaders"
for m in $modules; do
  vkd3d-compiler -x hlsl -b dxbc-tpf -p vs_4_1 -e "${m}_vertex" -o "$shaders/${m}_vs.cso" "$d3d/src/shaders.hlsl"
  vkd3d-compiler -x hlsl -b dxbc-tpf -p ps_4_1 -e "${m}_fragment" -o "$shaders/${m}_ps.cso" "$d3d/src/shaders.hlsl"
done
echo "compiled $(ls "$shaders" | wc -l) shaders from $d3d with $(vkd3d-compiler --version | head -n 1)"
export GPUI_SHADERS_DIR="$shaders"
for t in $TARGETS; do
  echo "== $t"
  cargo build --release --locked --target "$t"
  name="git-eze-$version-$t"
  case "$t" in
    *windows*)
      wixl -v -a x64 -D Version="$version" -D Exe="target/$t/release/git-eze.exe" \
        -D CliExe="target/$t/release/git-eze-cli.exe" -D License=LICENSE \
        -o "$dist/$name.msi" packaging/windows/git-eze.wxs
      sh packaging/windows/finalize-msi.sh "$dist/$name.msi"
      asset="$name.msi" ;;
    *)
      stage=$(mktemp -d)
      mkdir "$stage/$name"
      cp "target/$t/release/git-eze" "target/$t/release/git-eze-cli" LICENSE README.md "$stage/$name/"
      tar -C "$stage" -czf "$dist/$name.tar.gz" "$name"
      rm -rf "$stage"
      asset="$name.tar.gz" ;;
  esac
  (cd "$dist" && sha256sum "$asset" > "$asset.sha256")
done
ls -l "$dist"
