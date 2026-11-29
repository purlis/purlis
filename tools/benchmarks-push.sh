#!/usr/bin/env bash
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0

# **Push the local `benchmarks` branch, over a point another writer pushed meanwhile** (#8014).
# Three jobs record to `benchmarks` (ci.yml's bench-record, stress.yml's stress-record and
# budget-run.yml's budget-record), each through github-action-benchmark with `auto-push: false`,
# which leaves its point as a commit on the local `benchmarks` branch. Nothing orders the three
# across workflows, and one concurrency group for all of them would not: GitHub keeps one pending
# run per group, so a third would cancel the one waiting and lose its point. So each pushes here:
# a push that lost the race fetches the branch, rebases its commit onto it and tries again.
#
# A writer keeps its own data set, its own `<dir>/data.js`, so the rebase over another writer's
# point is clean. Two points of the same data set at once (two legs of stress.yml, or two runs of
# one record job) both append to it, and the rebase merges the file with
# `tools/benchmarks-data-merge.mjs` (#8041), which keeps the points either side added and drops
# the ones either side removed (#8095), in the order they were taken. A clash that driver cannot
# settle, or a rebase that fails for any other reason, is one `::error::` naming the file and, when
# the driver refused it, why, and the branch keeps the first.
#
#   tools/benchmarks-push.sh      from the checkout the action committed in
#
# `TOKEN`, when set, is handed to git for this push and fetch alone, for a checkout made with
# `persist-credentials: false`, through `GIT_CONFIG_*` in git's environment, never its arguments.
# `TRIES` (5) and `WAIT` (seconds, 5) pace the tries.
set -euo pipefail
tries=${TRIES:-5}
wait=${WAIT:-5}

# The rebase checks out `benchmarks`, which holds no `tools/`, so the driver runs from a copy.
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
scratch=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/benchmarks-push.XXXXXX")
trap 'rm -rf "$scratch"' EXIT
cp "$here/benchmarks-data-merge.mjs" "$scratch/"
# Why the driver refused a merge, for this script's one error rather than an error of its own.
export BENCHMARKS_MERGE_REFUSALS="$scratch/refusals"
printf '*/data.js merge=benchmark-data\n' >"$scratch/attributes"

# One more setting in git's environment, after any already there.
config() {
  local n=${GIT_CONFIG_COUNT:-0}
  export "GIT_CONFIG_KEY_$n=$1" "GIT_CONFIG_VALUE_$n=$2"
  export GIT_CONFIG_COUNT=$((n + 1))
}
config core.attributesFile "$scratch/attributes"
config merge.benchmark-data.name "github-action-benchmark's data.js, points added kept and points removed dropped"
config merge.benchmark-data.driver "node '$scratch/benchmarks-data-merge.mjs' %O %A %B %P"
if [ -n "${TOKEN:-}" ]; then
  auth=$(printf 'x-access-token:%s' "$TOKEN" | base64 | tr -d '\n')
  echo "::add-mask::$auth"
  config http.https://github.com/.extraheader "AUTHORIZATION: basic $auth"
fi

for attempt in $(seq "$tries"); do
  if git push origin refs/heads/benchmarks:refs/heads/benchmarks; then
    exit 0
  fi
  [ "$attempt" -lt "$tries" ] || break
  sleep $((attempt * wait))
  git fetch origin +refs/heads/benchmarks:refs/remotes/origin/benchmarks
  if ! git rebase origin/benchmarks benchmarks; then
    clashed=$(git diff --name-only --diff-filter=U | tr '\n' ' ')
    git rebase --abort 2>/dev/null || true
    if [ -s "$BENCHMARKS_MERGE_REFUSALS" ]; then
      why=$(tr '\n' ';' <"$BENCHMARKS_MERGE_REFUSALS")
      echo "::error title=Benchmark point not recorded::another run pushed a point to ${clashed% } first, and the two could not be merged (${why%;}); this run's point was not recorded"
    elif [ -n "$clashed" ]; then
      echo "::error title=Benchmark point not recorded::another run pushed a point to ${clashed% } first, and the two could not be merged; this run's point was not recorded"
    else
      echo "::error title=Benchmark point not recorded::the rebase onto the branch another run pushed failed with no clash (see git's message above); this run's point was not recorded"
    fi
    exit 1
  fi
done
echo "::error title=Benchmark point not recorded::the push to benchmarks was refused $tries times"
exit 1
