# syntax=docker/dockerfile:1
# Release builds, run by .github/workflows/release.yml on the org's self-hosted x64 Linux runner:
#   docker build -f packaging/Dockerfile --output type=local,dest=dist .
# The last stage is only the assets, so `--output` writes them to dist/ with no bind mount (the runner cannot use
# job containers; see ci/Dockerfile's header). Linux x86_64 natively, Linux aarch64 against Debian's arm64
# libraries, Windows x86_64 through the GNU target (mingw-w64), packed into an MSI by wixl (msitools). Why GNU and
# not MSVC: the MSVC target needs Microsoft's Windows SDK, which only comes with Microsoft's licence (plan, phase
# 13f "Platform support"). No macOS: there is no Mac to build or check on.
FROM rust:1-bookworm AS build
RUN dpkg --add-architecture arm64 && apt-get update \
 && apt-get install -y --no-install-recommends libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev \
    libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev libssl-dev pkg-config git \
    gcc-aarch64-linux-gnu libc6-dev-arm64-cross gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 wixl \
    libxkbcommon-dev:arm64 libxkbcommon-x11-dev:arm64 libwayland-dev:arm64 libvulkan-dev:arm64 \
    libx11-xcb-dev:arm64 libxcb1-dev:arm64 libfontconfig-dev:arm64 libfreetype-dev:arm64 \
 && rm -rf /var/lib/apt/lists/* \
 && rustup target add aarch64-unknown-linux-gnu x86_64-pc-windows-gnu
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    PKG_CONFIG_ALLOW_CROSS=1 \
    PKG_CONFIG_PATH_aarch64_unknown_linux_gnu=/usr/lib/aarch64-linux-gnu/pkgconfig
WORKDIR /w
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=rustygit-registry \
    --mount=type=cache,target=/w/target,id=rustygit-release-target \
    sh packaging/package.sh /dist

FROM scratch AS dist
COPY --from=build /dist /
