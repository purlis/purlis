#!/usr/bin/env bash
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0
# The cluster operator's image of this build, for a CI job's own test: operator/Dockerfile around
# the one binary in <context>, tagged <tag>, on Docker's own builder. Run from the repository's
# root.
#
# Its CA bundle is copied out of the runner base `runner-image/base.json` pins, pulled by digest,
# so Ubuntu's archive is never asked (ADR 0078 as amended 2026-11-30). When that pin is stale or
# missing, the image installs ca-certificates from the archive, as the published one does, and
# says so; a build whose apt could not reach the archive then ends on that one cause. Each step
# that fetches is asked up to four times, 30 s more apart each time.
# Usage: operator/build-here.sh <context> <tag>
set -euo pipefail
context=${1:?context}
tag=${2:?tag}
again() {
  for try in 1 2 3 4; do
    "$@" && return 0
    [ "$try" = 4 ] && break
    echo "::warning::try $try of 4 failed: $*; asking again in $((try * 30)) s"
    sleep $((try * 30))
  done
  return 1
}
base=$(node tools/fixture-images.mjs --manifest runner-image/base.json from runner-base --pull)
args=(--file operator/Dockerfile --tag "$tag")
if [ "$base" = base ]; then
  echo "::warning title=The operator image's certificates fetched here::runner-image/base.json holds no current pin of the runner base, so this image installs ca-certificates from Ubuntu's archive"
else
  args+=(--build-arg CERTIFICATES=pinned --build-arg "RUNNER_BASE=$base")
fi
log=$(mktemp "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/operator-build-log.XXXXXX")
build() { docker build "${args[@]}" "$context" 2>&1 | tee "$log"; }
if ! again build; then
  node tools/fixture-images.mjs cause "$log" || echo "::error title=The operator image did not build::docker build of operator/Dockerfile failed 4 times; its log is above"
  exit 1
fi
