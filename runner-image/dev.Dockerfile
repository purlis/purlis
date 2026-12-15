# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# **The dev-lane runner image** (#9610): purlis's runner image, `RUNNER`, with the build
# toolchain purlis's own repository needs. Red first: it adds nothing yet, so
# `tools/runner-image-dev-check.sh` finds no cargo on a runner of it, as remote probe 1b did.
ARG RUNNER
FROM ${RUNNER}
