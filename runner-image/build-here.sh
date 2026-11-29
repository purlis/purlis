#!/usr/bin/env bash
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0
# The runner image of this build, for a CI job's own test (#8248): runner-image/Dockerfile around
# the `purlis` and plugin in <context>, tagged <tag>, on Docker's own builder. Run from the
# repository's root; needs GH_TOKEN only when the base is built here.
#
# Built on the base `runner-image/base.json` pins, pulled by digest, so only purlis's own layers
# are built and Ubuntu's archive is never asked. When that pin is stale or missing the base is
# built here, from the archive, with gh's and glab's packages fetched and checked first
# (runner-image/fetch-forge-programs.sh), and a build whose apt could not reach the archive ends
# on that one cause. Each step that fetches is asked up to four times, 30 s more apart each time.
# Usage: runner-image/build-here.sh <context> <tag>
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
args=(--file runner-image/Dockerfile --build-arg "BASE=$base" --tag "$tag")
if [ "$base" = base ]; then
  arch=$(dpkg --print-architecture)
  runner-image/fetch-forge-programs.sh "$arch" "$RUNNER_TEMP/forge-programs"
  args+=(--build-context "forge-programs-$arch=$RUNNER_TEMP/forge-programs")
fi
log=$(mktemp)
build() { docker build "${args[@]}" "$context" 2>&1 | tee "$log"; }
if ! again build; then
  node tools/fixture-images.mjs cause "$log" || echo "::error title=The runner image did not build::docker build of runner-image/Dockerfile failed 4 times; its log is above"
  exit 1
fi
