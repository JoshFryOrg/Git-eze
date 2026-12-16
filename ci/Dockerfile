# syntax=docker/dockerfile:1
# The Linux gate (fmt, clippy, tests) in a container, for a local check from Windows or macOS before a pull request:
# `docker build -f ci/Dockerfile .`. CI itself runs the same gate directly on its runners (pr-checks.yml, and per
# platform in deploy.yml), so this image is for local use only. Cache mounts keep the registry and target on the
# Docker host between runs.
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
RUN --mount=type=cache,target=/usr/local/cargo/registry,id=git-eze-registry \
    --mount=type=cache,target=/w/target,id=git-eze-target \
    cargo fmt --check \
 && cargo clippy --all-targets -- -D warnings \
 && cargo test
