# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# purlis's cluster operator image (#2054). Built from a context holding ONE file: the
# `purlis-cluster-operator` binary compiled on Ubuntu 24.04 with the repository's pinned
# toolchain, so nothing else of the repository can reach the image. Built for each architecture
# and checked (`tools/operator-image-check.mjs`) by `.github/workflows/operator-image.yml`.
#
# The base is the runner image's (runner-image/Dockerfile): the C library the binary was linked
# against, pinned by the digest of its multi-architecture index, moved by Dependabot.
#
# **Its certificates, two ways** (ADR 0078 as amended 2026-11-30). The operator talks to the
# cluster's API server, over TLS with the cluster's own certificate authority, and to GitHub for a
# Pool opted in to minting (#4206), which needs the public ones: the CA bundle at
# /etc/ssl/certs/ca-certificates.crt, where rustls's native roots look for it.
#   - `CERTIFICATES=archive`, the default, installs `ca-certificates` from Ubuntu's archive. The
#     published image is built so, and carries the bundle of the day it was built (D-8248-4).
#   - `CERTIFICATES=pinned` with `RUNNER_BASE=<the pin of runner-image/base.json>` copies the
#     bundle out of that runner base, pulled by digest, and asks the archive for nothing. Every CI
#     build is built so (`operator/build-here.sh`, and operator-image.yml's run of a pull
#     request), so a mirror that does not answer cannot fail one (run 46421240189).
# BuildKit builds only the stages the last one needs, so neither way builds the other's.
ARG CERTIFICATES=archive
ARG RUNNER_BASE=scratch

FROM ubuntu:26.04@sha256:a8417def3fc37c2d8cf513fe69ef871d415a45a27847779fae461c5047710edd AS os

FROM os AS archive
RUN apt-get update \
 && apt-get install --yes --no-install-recommends ca-certificates \
 && rm -rf /var/lib/apt/lists/*

FROM ${RUNNER_BASE} AS runner-base

FROM os AS pinned
COPY --from=runner-base /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt

FROM ${CERTIFICATES}

COPY --chmod=0755 purlis-cluster-operator /usr/local/bin/purlis-cluster-operator

# A numbered user who is not root, so the cluster can check `runAsNonRoot`.
USER 65532:65532

ENTRYPOINT ["/usr/local/bin/purlis-cluster-operator"]
