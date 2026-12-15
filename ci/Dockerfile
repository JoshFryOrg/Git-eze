# syntax=docker/dockerfile:1
# The gate (fmt, clippy, tests) on Linux, run by .github/workflows/ci.yml through `docker build`. A build rather
# than a job `container:`, because the runner could not mount its own Node into a job container ("/__e/node24/bin/node:
# no such file or directory", run 49331793247, 2026-12-14), and a build sends its context over the Docker API, so it
# works whether or not the runner itself runs in Docker. Cache mounts keep the registry and target on the Docker host.
#
# Cross-builds on the same x64 runner (maintainer's request, 2026-12-15): aarch64 Linux is linted and linked against
# arm64 libraries from Debian multiarch; Windows is linted through the GNU target (mingw), which compiles every
# cfg(windows) path. Not here, and why (proved with docker build, 2026-12-15): the MSVC targets stop in gpui's build
# script (needs `llvm-rc`) and aws-lc-sys's C build (needs the Windows SDK, which only comes with Microsoft's licence);
# the Apple targets stop in aws-lc-sys's C build (`cc` has no `-arch`: it needs Apple's clang and SDK).
FROM rust:1-bookworm
RUN dpkg --add-architecture arm64 && apt-get update \
 && apt-get install -y --no-install-recommends libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev \
    libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev libssl-dev pkg-config git \
    gcc-aarch64-linux-gnu libc6-dev-arm64-cross gcc-mingw-w64-x86-64 \
    libxkbcommon-dev:arm64 libxkbcommon-x11-dev:arm64 libwayland-dev:arm64 libvulkan-dev:arm64 \
    libx11-xcb-dev:arm64 libxcb1-dev:arm64 libfontconfig-dev:arm64 libfreetype-dev:arm64 \
 && rm -rf /var/lib/apt/lists/* \
 && rustup component add rustfmt clippy \
 && rustup target add aarch64-unknown-linux-gnu x86_64-pc-windows-gnu
RUN git config --global user.name ci && git config --global user.email ci@localhost \
 && git config --global init.defaultBranch main
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    PKG_CONFIG_ALLOW_CROSS=1 \
    PKG_CONFIG_PATH_aarch64_unknown_linux_gnu=/usr/lib/aarch64-linux-gnu/pkgconfig
WORKDIR /w
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=rustygit-registry \
    --mount=type=cache,target=/w/target,id=rustygit-target \
    cargo fmt --check \
 && cargo clippy --all-targets -- -D warnings \
 && cargo test \
 && cargo clippy --all-targets --target aarch64-unknown-linux-gnu -- -D warnings \
 && cargo build --target aarch64-unknown-linux-gnu \
 && cargo clippy --all-targets --target x86_64-pc-windows-gnu -- -D warnings
