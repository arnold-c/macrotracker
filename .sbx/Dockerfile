# syntax=docker/dockerfile:1

# Project-specific Pi sandbox image for Rust projects.
#
# Create project-local copies with:
#
#   pi-sbx-init-project --lang=rust
#
# Then build and push with:
#
#   pi-sbx-build-project --push
#
# Run it with:
#
#   pi-sbx

FROM callumarnold/sandbox:pi

USER root

RUN set -eux; \
    apt-get update; \
    DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
      build-essential \
      ca-certificates \
      curl \
      pkg-config \
      libssl-dev; \
    rm -rf /var/lib/apt/lists/*

USER 1000

ENV RUSTUP_HOME=/home/agent/.rustup \
    CARGO_HOME=/home/agent/.cargo \
    PATH=/home/agent/.cargo/bin:/home/agent/.config/pi/agent/bin:/usr/local/bin:/opt/node-v25.9.0/bin:/opt/pi/npm/bin:/usr/local/sbin:/usr/sbin:/usr/bin:/sbin:/bin

RUN set -eux; \
    curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable; \
    rustc --version; \
    cargo --version

COPY . .
RUN cargo fetch
