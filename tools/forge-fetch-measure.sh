#!/usr/bin/env bash
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0
#
# One forge fetch, measured phase by phase (R-011, R-013; #9341, B3 of code to runners).
#
# Runs INSIDE a runner container, run by `.github/workflows/forge-fetch-measure.yml`:
#
#     forge-fetch-measure.sh <repository url> <output dir>
#
# It takes the tip of the repository's default branch by `git ls-remote`, fetches that exact oid
# into an empty repository (`git fetch <url> <oid>`, protocol v2, no tags: the fetch G2's
# quarantine makes), and then fetches it again into the same repository. It writes
# `<output dir>/result.md`, a Markdown table of:
#
# - each phase of the first fetch: how long it took, the longest stretch with nothing said, the
#   peak memory of git's processes and the peak disk of the repository during it;
# - the second fetch, which downloads nothing: what connecting and negotiating cost alone;
# - the oid that does not exist, fetched: what the forge answers.
#
# Nothing here reads git's output to decide anything. Git's progress lines are only timestamped
# and counted, as a measurement of the fetch.
#
# A fetch that fails, or that leaves the repository without the oid or with nothing on disk, fails
# the script: a table of zeroes is not a measurement. `forge-fetch-measure.test.mjs` holds that.

set -euo pipefail

url=${1:?repository url}
out=${2:?output dir}
work=$(mktemp -d "${TMPDIR:-/tmp}/forge-fetch.XXXXXX")
cd "$work"
git init --quiet repo
cd repo

oid=$(git ls-remote "$url" HEAD | cut -f1)
# bash before 5 (macOS's own, where the tests also run) has no EPOCHREALTIME.
now() { printf '%s' "${EPOCHREALTIME:-$(perl -MTime::HiRes=time -e 'printf "%.6f", time')}"; }

# `tr` into a pipe holds its lines back until a buffer fills, which would stamp them all at once.
split_lines() {
  if command -v stdbuf > /dev/null; then stdbuf -oL tr '\r' '\n'; else tr -u '\r' '\n'; fi
}

# Every half second: the time, the memory of all of git's processes (KiB) and the repository's
# disk (KiB).
sample() {
  while :; do
    rss=$(awk '/^Name:/ { git = ($2 ~ /^git/) } /^VmRSS:/ { if (git) s += $2 } END { print s + 0 }' /proc/[0-9]*/status 2>/dev/null || echo 0)
    disk=$(du -sk "$work/repo/.git" 2>/dev/null | cut -f1)
    printf '%s\t%s\t%s\n' "$(now)" "$rss" "${disk:-0}" >> "$work/samples.tsv"
    sleep 0.5
  done
}

: > "$work/samples.tsv"
sample &
sampler=$!

t0=$(now)
fetched=0
git -c protocol.version=2 fetch --progress --no-tags "$url" "$oid" 2>&1 \
  | split_lines | while IFS= read -r line; do
      if [ -n "$line" ]; then printf '%s\t%s\n' "$(now)" "$line"; fi
    done > "$work/progress.tsv" || fetched=$?
t1=$(now)
kill "$sampler" 2>/dev/null || true

# KiB of everything the fetch left: the pack, or loose objects where it was small enough to unpack.
kept=$(git count-objects -v | awk '/^size:/ || /^size-pack:/ { s += $2 } END { print s + 0 }')

if [ "$fetched" -ne 0 ] || ! git cat-file -e "$oid^{commit}" 2>/dev/null || [ "$kept" -eq 0 ]; then
  echo "forge-fetch-measure: nothing to measure: the fetch of $oid exited $fetched and kept $kept KiB" >&2
  tail -n 20 "$work/progress.tsv" | cut -f2- >&2
  exit 1
fi

# The same fetch again: the repository holds the oid, so nothing is downloaded. A ref names it
# first: without one, git walks all of its history to check it is whole, and that is timed too.
git update-ref refs/measured/tip "$oid"
r0=$(now)
git -c protocol.version=2 fetch --quiet --no-tags "$url" "$oid" 2>&1
r1=$(now)

# An oid the forge does not hold.
missing=0123456789abcdef0123456789abcdef01234567
m0=$(now)
said=$(git -c protocol.version=2 fetch --quiet --no-tags "$url" "$missing" 2>&1 | tr '\n' ' ' | cut -c1-200 || true)
m1=$(now)

peak_cgroup=$(cat /sys/fs/cgroup/memory.peak 2>/dev/null || echo "")

# Phases, from the first progress line of each kind. Before the first line git is connecting and
# negotiating; `remote:` lines are the server counting and compressing; then receiving; then
# resolving deltas; after the last line git checks what it took is whole.
awk -F '\t' -v t0="$t0" -v t1="$t1" -v samples="$work/samples.tsv" '
function phase_of(text) {
  if (text ~ /Receiving objects|^remote: Total/) return "receiving the pack"
  if (text ~ /Resolving deltas/) return "resolving deltas"
  return "the server counting and compressing"
}
BEGIN {
  order[1] = "connecting and negotiating"
  order[2] = "the server counting and compressing"
  order[3] = "receiving the pack"
  order[4] = "resolving deltas"
  order[5] = "checking what came"
  for (i = 1; i <= 5; i++) { start[order[i]] = -1; quiet[order[i]] = 0 }
  prev = t0; cur = "connecting and negotiating"
}
# Only progress lines count: the summary git prints at the end ("From <url>") comes after its
# check of what came, and would take that time from the last phase.
$2 !~ /^(remote:|Receiving objects|Resolving deltas)/ { next }
{
  p = phase_of($2)
  if (start[p] < 0) start[p] = $1
  gap = $1 - prev
  if (gap > quiet[p]) quiet[p] = gap
  prev = $1; last = p
}
END {
  # The gap before the first line belongs to connecting; the one after the last, to the check.
  first = ""
  for (i = 2; i <= 4; i++) if (start[order[i]] >= 0 && (first == "" || start[order[i]] < first)) first = start[order[i]]
  if (first == "") first = t1
  start["connecting and negotiating"] = t0
  quiet["connecting and negotiating"] = first - t0
  start["checking what came"] = prev
  quiet["checking what came"] = t1 - prev
  # Close each phase where the next that ran begins.
  n = 0
  for (i = 1; i <= 5; i++) if (start[order[i]] >= 0) { n++; names[n] = order[i] }
  for (k = 1; k <= n; k++) { b[k] = start[names[k]] }
  for (k = 1; k <= n; k++) {
    e = (k < n) ? b[k + 1] : t1
    peak_rss[k] = 0; peak_disk[k] = 0
  }
  while ((getline s < samples) > 0) {
    split(s, f, "\t")
    ts = f[1] + 0; rss = f[2] + 0; dsk = f[3] + 0
    for (k = n; k >= 1; k--) if (ts >= b[k]) { if (rss > peak_rss[k]) peak_rss[k] = rss; if (dsk > peak_disk[k]) peak_disk[k] = dsk; break }
  }
  print "| phase | took | longest quiet stretch | peak memory of git | peak disk of the repository |"
  print "|---|---|---|---|---|"
  for (k = 1; k <= n; k++) {
    e = (k < n) ? b[k + 1] : t1
    printf "| %s | %.1f s | %.1f s | %.0f MiB | %.0f MiB |\n", names[k], e - b[k], quiet[names[k]], peak_rss[k] / 1024, peak_disk[k] / 1024
  }
}' "$work/progress.tsv" > "$work/phases.md"

{
  echo "### A forge fetch of one exact oid (#9341, B3)"
  echo
  echo "- repository: \`$url\`; oid \`$oid\`"
  echo "- the fetch: \`git -c protocol.version=2 fetch --no-tags <url> <oid>\` into an empty repository, in the runner image, memory held to \`$(cat /sys/fs/cgroup/memory.max 2>/dev/null || echo unknown)\` bytes"
  awk -v a="$t0" -v b="$t1" -v kib="$kept" 'BEGIN { s = b - a; mib = kib / 1024; printf "- whole fetch: %.1f s; kept on disk: %.1f MiB; %.2f s a MiB, %.1f MiB/s\n", s, mib, (mib > 0 ? s / mib : 0), (s > 0 ? mib / s : 0) }'
  awk -v a="$r0" -v b="$r1" 'BEGIN { printf "- the same fetch again, nothing to download (connecting and negotiating alone): %.2f s\n", b - a }'
  awk -v a="$m0" -v b="$m1" -v said="$said" 'BEGIN { printf "- an oid the forge does not hold: answered in %.2f s: `%s`\n", b - a, said }'
  [ -n "$peak_cgroup" ] && echo "- the container cgroup peak: $((peak_cgroup / 1024 / 1024)) MiB"
  echo
  cat "$work/phases.md"
} > "$out/result.md"
cat "$out/result.md"
