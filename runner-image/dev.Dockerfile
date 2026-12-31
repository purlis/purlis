# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# **The dev-lane runner image** (#9610): purlis's runner image, `RUNNER`, with the build
# toolchain purlis's own repository needs. A lane on a pool of this image can build and test
# purlis itself (`cargo check -p purlis-core`, the app's unit tests) without installing anything.
# It is a layer a pool opts into, not part of the runner image: a pool that only runs chats does
# not carry compilers. What it adds is docs/runner-image.md's "The dev-lane image".
#
# Built on `RUNNER`, given by digest (`ghcr.io/purlis/purlis-runner@sha256:<digest>`, or a local
# tag in a CI job), from a build context that holds only the repository's `rust-toolchain.toml`.
# `tools/runner-image-dev-check.sh` checks the result as a Docker pool runs it.
ARG RUNNER

# rustup-init and Node.js, each its vendor's own release file, pinned by version and checked by
# SHA-256 as it is fetched, for the architecture being built. The sums are the ones each release
# publishes (`rustup-init.sha256`, Node's `SHASUMS256.txt`). Moving to a new version is its URLs
# and sums in both stages, by hand. Node's major follows `.nvmrc`; the check refuses another.
FROM scratch AS dev-programs-amd64
ADD --chmod=0755 --checksum=sha256:b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55 \
    https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-unknown-linux-gnu/rustup-init /rustup-init
ADD --checksum=sha256:e18f625c59096773a08eabc889e41a9b44a265478ca3ad36441b66f8216dde17 \
    https://nodejs.org/dist/v24.24.0/node-v24.24.0-linux-x64.tar.xz /node.tar.xz

FROM scratch AS dev-programs-arm64
ADD --chmod=0755 --checksum=sha256:9f608c142e0e38a78957d0661ba1dfaf0b6fb37184cfaa4b9a0aa57af6184282 \
    https://static.rust-lang.org/rustup/archive/1.29.3/aarch64-unknown-linux-gnu/rustup-init /rustup-init
ADD --checksum=sha256:1d72b6c0f94bed300f455af7a57c373b1b899cf6768c51176b336a200db5de31 \
    https://nodejs.org/dist/v24.24.0/node-v24.24.0-linux-arm64.tar.xz /node.tar.xz

FROM dev-programs-${TARGETARCH} AS dev-programs

FROM ${RUNNER}

# Rust lives outside the home, read-only to the image's user, as a Docker pool's read-only root
# keeps it, and is found through `PATH` alone. A chat starts from an empty environment and the
# variables `chatenv.rs` keeps, `PATH` and `HOME` among them but not `RUSTUP_HOME`, so the
# toolchain's own `bin` is on `PATH`, through `/usr/local/rust`, and rustup, which reads the
# repository's file only while the image is built, is not in the image. `CARGO_HOME` is left
# unset, so cargo's registry and git caches are in the runner's home, on its pool volume, and a
# sandboxed chat's in its project's cache home (`sandbox/caches.rs`); both outlive the chat, so a
# second build downloads nothing again. A build's `target/` is in the project's clone, on the
# same volume.
ENV PATH=/usr/local/rust/bin:/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin

USER 0:0

# build-essential (cc, make, the C library's headers) and pkg-config: what purlis's crates'
# build scripts call (bundled SQLite, ring). curl: what a lane fetches with. xz-utils: to unpack
# Node's release here. unzip: what `tools/story-baselines-pull.mjs` unpacks a run's pictures with. apt asks the archive for a file up to five more times before it fails the
# build (#5176).
#
# The toolchain is the one the repository's `rust-toolchain.toml` names, with its components
# (rustfmt, clippy): `rustup toolchain install` reads the file, so a bump of the file is a bump of
# the image with no edit here. rustup checks each component it downloads against the channel's
# manifest, and is then removed with its proxies. With no rustup, a project's own toolchain file
# is not read on a runner: every crate there builds with this toolchain.
#
# Node and npm go under /usr/local, from Node's own release, as Node's images place them.
# Corepack, which Node 24 also ships, is removed: it fetches a package manager the repository
# does not use (ADR 0078 rejected pnpm), so none is reached through it. Nothing is written under the image's home: the step runs with root's own `HOME`, not the
# image's, whose folder seeds every runner's home volume.
RUN --mount=type=bind,from=dev-programs,target=/dev-programs \
    --mount=type=bind,source=rust-toolchain.toml,target=/toolchain/rust-toolchain.toml \
    apt-get --option Acquire::Retries=5 update \
 && apt-get --option Acquire::Retries=5 install --yes --no-install-recommends \
      build-essential pkg-config curl unzip xz-utils \
 && rm -rf /var/lib/apt/lists/* \
 && tar --extract --xz --file /dev-programs/node.tar.xz --directory /usr/local \
      --strip-components=1 --no-same-owner \
 && rm -rf /usr/local/bin/corepack /usr/local/lib/node_modules/corepack \
 && export HOME=/root RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/tmp/rustup-cargo \
 && /dev-programs/rustup-init -y --no-modify-path --profile minimal --default-toolchain none \
 && cd /toolchain \
 && "$CARGO_HOME/bin/rustup" toolchain install \
 && channel=$(sed -nE 's/^channel *= *"([^"]+)".*/\1/p' rust-toolchain.toml) \
 && test -n "$channel" \
 && set -- "$RUSTUP_HOME/toolchains/$channel"-* \
 && test "$#" = 1 && test -x "$1/bin/rustc" \
 && ln -s "$1" /usr/local/rust \
 && /usr/local/rust/bin/rustc --version \
 && rm -rf "$CARGO_HOME" "$RUSTUP_HOME/downloads" "$RUSTUP_HOME/tmp" "$RUSTUP_HOME/update-hashes" \
      "$RUSTUP_HOME/settings.toml" /root/.cache \
 && test -z "$(find /home/purlis ! -user 10001 -print -quit)"

USER 10001:10001
