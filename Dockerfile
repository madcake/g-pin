# syntax=docker/dockerfile:1.7

ARG RUST_VERSION=1.100.1
ARG CHEF_VERSION=0.1.78

FROM rust:${RUST_VERSION}-bookworm AS base
ENV DEBIAN_FRONTEND=noninteractive \
    CARGO_HOME=/usr/local/cargo \
    CARGO_TARGET_DIR=/opt/gpin-target \
    CARGO_TERM_COLOR=always

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
      cmake \
      pkg-config \
      libfreetype-dev \
      libfontconfig1-dev \
      libx11-dev \
      libxcb1-dev \
      libxkbcommon-dev \
      libxkbcommon-x11-dev \
      libwayland-dev \
      libgl1-mesa-dev \
      libegl1-mesa-dev \
      libgtk-3-dev \
      libwebkit2gtk-4.1-dev \
      libsoup-3.0-dev \
      dpkg \
    && rm -rf /var/lib/apt/lists/* \
    && rustup component add clippy

FROM base AS chef
ARG CHEF_VERSION
RUN cargo install --locked cargo-chef --version "${CHEF_VERSION}"

FROM chef AS planner
WORKDIR /src
COPY Cargo.toml Cargo.lock build.rs ./
COPY assets/ ./assets/
COPY src/ ./src/
COPY tests/ ./tests/
RUN cargo chef prepare --recipe-path /recipe.json

FROM chef AS deps
WORKDIR /src
COPY --from=planner /recipe.json /recipe.json
# Pre-compile all crates + dev-dependencies for debug/test and pre-generate .rmeta
# check artifacts for fast offline cargo check / clippy / test in derived stages.
RUN cargo chef cook --locked --all-targets --recipe-path /recipe.json \
    && cargo chef cook --check --locked --all-targets --recipe-path /recipe.json \
    && rm -rf "${CARGO_TARGET_DIR}/debug/incremental"

FROM base AS ci
WORKDIR /workspace
COPY --from=deps /usr/local/cargo /usr/local/cargo
COPY --from=deps /opt/gpin-target /opt/gpin-target
CMD ["bash", "-lc", "cargo check --offline --locked --all-targets && cargo clippy --offline --locked --all-targets -- -D warnings && cargo test --offline --locked"]

FROM deps AS release-deps
WORKDIR /src
COPY --from=planner /recipe.json /recipe.json
RUN cargo chef cook --release --locked --recipe-path /recipe.json \
    && rm -rf "${CARGO_TARGET_DIR}/release/incremental"

FROM base AS release-builder
WORKDIR /workspace
COPY --from=release-deps /usr/local/cargo /usr/local/cargo
COPY --from=release-deps /opt/gpin-target /opt/gpin-target
COPY Cargo.toml Cargo.lock build.rs ./
COPY assets/ ./assets/
COPY packaging/ ./packaging/
COPY src/ ./src/
RUN cargo build --offline --release --locked
