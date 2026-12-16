# syntax=docker/dockerfile:1
# Release builds, run by .github/workflows/release.yml on the org's self-hosted x64 Linux runner:
#   docker build -f packaging/Dockerfile --output type=local,dest=dist .
# The last stage is only the assets, so `--output` writes them to dist/ with no bind mount (the runner cannot use
# job containers; see ci/Dockerfile's header). Linux x86_64 natively, Linux aarch64 against Debian's arm64
# libraries, Windows x86_64 through the GNU target (mingw-w64), packed into an MSI by wixl (msitools). Why GNU and
# not MSVC: the MSVC target needs Microsoft's Windows SDK, which only comes with Microsoft's licence (plan, phase
# 13f "Platform support"). No macOS: there is no Mac to build or check on.

# gpui's Direct3D shaders (HLSL, shader model 4.1, compiled to DXBC) are compiled here with vkd3d-shader's
# vkd3d-compiler (LGPL-2.1 tool, run at build time only; nothing of it ships), because gpui's own build compiles
# them with Microsoft's fxc.exe, which runs only on Windows (plan D16, answered B). Built from a pinned commit:
# releases up to 1.19 reject SV_ClipDistance (used by gpui's sprite shaders); the commit below accepts it. A hand
# pin Dependabot cannot move (rulebook/dependencies.md): the full commit id is the checksum, checked after fetch.
FROM debian:bookworm-slim AS vkd3d
ARG VKD3D_COMMIT=3d463080636327108bfed063deb0e3dc80181362
RUN apt-get update && apt-get install -y --no-install-recommends build-essential pkg-config spirv-headers \
    libvulkan-dev libjson-perl flex bison autoconf automake libtool git ca-certificates mingw-w64-tools \
 && rm -rf /var/lib/apt/lists/*
RUN git init -q /src && cd /src \
 && git fetch -q --depth 1 https://gitlab.winehq.org/wine/vkd3d.git "$VKD3D_COMMIT" && git checkout -q FETCH_HEAD \
 && test "$(git rev-parse HEAD)" = "$VKD3D_COMMIT" \
 && ./autogen.sh && ./configure --disable-tests --disable-doxygen-doc --disable-shared --prefix=/opt/vkd3d \
    WIDL=x86_64-w64-mingw32-widl \
 && make -j"$(nproc)" install

FROM rust:1-bookworm AS build
RUN dpkg --add-architecture arm64 && apt-get update \
 && apt-get install -y --no-install-recommends libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev \
    libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev libssl-dev pkg-config git \
    gcc-aarch64-linux-gnu libc6-dev-arm64-cross gcc-mingw-w64-x86-64 g++-mingw-w64-x86-64 wixl msitools \
    libxkbcommon-dev:arm64 libxkbcommon-x11-dev:arm64 libwayland-dev:arm64 libvulkan-dev:arm64 \
    libx11-xcb-dev:arm64 libxcb1-dev:arm64 libfontconfig-dev:arm64 libfreetype-dev:arm64 \
 && rm -rf /var/lib/apt/lists/* \
 && rustup target add aarch64-unknown-linux-gnu x86_64-pc-windows-gnu
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CC_aarch64_unknown_linux_gnu=aarch64-linux-gnu-gcc \
    PKG_CONFIG_ALLOW_CROSS=1 \
    PKG_CONFIG_PATH_aarch64_unknown_linux_gnu=/usr/lib/aarch64-linux-gnu/pkgconfig
COPY --from=vkd3d /opt/vkd3d/bin/vkd3d-compiler /usr/local/bin/vkd3d-compiler
WORKDIR /w
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=git-eze-registry \
    --mount=type=cache,target=/w/target,id=git-eze-release-target \
    sh packaging/package.sh /dist

FROM scratch AS dist
COPY --from=build /dist /
