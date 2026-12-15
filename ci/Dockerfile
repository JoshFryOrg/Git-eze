# syntax=docker/dockerfile:1
# The gate (fmt, clippy, tests) on Linux, run by .github/workflows/ci.yml through `docker build`. A build rather
# than a job `container:`, because the runner could not mount its own Node into a job container ("/__e/node24/bin/node:
# no such file or directory", run 49331793247, 2026-12-14), and a build sends its context over the Docker API, so it
# works whether or not the runner itself runs in Docker. Cache mounts keep the registry and target on the Docker host.
FROM rust:1-bookworm
RUN apt-get update \
 && apt-get install -y --no-install-recommends libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libvulkan-dev \
    libx11-xcb-dev libxcb1-dev libfontconfig-dev libfreetype-dev libssl-dev pkg-config git \
 && rm -rf /var/lib/apt/lists/* \
 && rustup component add rustfmt clippy
RUN git config --global user.name ci && git config --global user.email ci@localhost \
 && git config --global init.defaultBranch main
WORKDIR /w
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=rustygit-registry \
    --mount=type=cache,target=/w/target,id=rustygit-target \
    cargo fmt --check \
 && cargo clippy --all-targets -- -D warnings \
 && cargo test
