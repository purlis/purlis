#!/usr/bin/env bash
# Copyright 2026 Purlis
# SPDX-License-Identifier: Apache-2.0
#
# **The policy schema only grows from the base branch** (ADR 0125, amended 2026-11-27, §6;
# #7769, Q339.10).
#
#     tools/policy-schema-since-base.sh <base branch> <the test command...>
#
# Within `// purlis-policy 1` the policy schema only grows. `it/the_policy_schema_grows_only_additively`
# holds the built schema to the committed `docs/policy/schema-v1.cedarschema` byte for byte, so a
# pull request that edits both together passes it. This holds the head's schema to the snapshot
# the base branch holds, fetched with git, so an edit of the snapshot cannot carry a removal or a
# narrowing past the check.
#
# The base branch's snapshot is written to a file, and the test command runs with
# POLICY_SCHEMA_BASE naming it and POLICY_SCHEMA_HEAD naming the head's
# `crates/purlis-core/src/policy/schema.cedarschema`.
#
# It passes without running the command only when the base holds no snapshot yet, and no growth
# check either (the pull request that brings both). A base that holds
# `crates/purlis-core/src/policy/growth.rs` and no snapshot fails, and so does any git failure.
#
# **The gate runs the pull request's own code**: this script,
# `crates/purlis-core/src/policy/growth.rs`, the `#[ignore]`d test in
# `crates/purlis-core/tests/it/the_policy_schema_grows_only_additively.rs` and the CI step in
# `.github/workflows/ci.yml` all come from the head. A pull request can weaken
# any of them in the same change that breaks the rule, so a review of any pull request that
# touches one of them reads those diffs: there the check holds nothing on its own.
#
# CI's `rust` job runs it on a pull request with
#     cargo nextest run ... --run-ignored only -E 'test(/the_policy_schema_only_grows_from_the_base_branchs_snapshot$/)'
# and on a machine without nextest
#     tools/policy-schema-since-base.sh main cargo test -p purlis-core --test it \
#       the_policy_schema_only_grows_from_the_base_branchs_snapshot -- --ignored
set -euo pipefail

snapshot=docs/policy/schema-v1.cedarschema
schema=crates/purlis-core/src/policy/schema.cedarschema
module=crates/purlis-core/src/policy/growth.rs

if [ "$#" -lt 2 ]; then
  echo "usage: tools/policy-schema-since-base.sh <base branch> <the test command...>" >&2
  exit 2
fi
base=$1
shift

say() {
  echo "::notice title=Policy schema from the base branch::$1"
}

fail() {
  echo "::error title=Policy schema from the base branch::$1"
  exit 1
}

# Always fetched, never read from a ref already there: in CI the steps before this one ran the
# pull request's own code, which could have left any commit at `$ref`. The `+` overwrites it.
ref="refs/remotes/origin/$base"
git fetch --quiet --no-tags --depth=1 origin "+refs/heads/$base:$ref"

# `ls-tree` prints a path the ref holds and nothing for one it does not; a bad ref or any other
# failure exits non-zero, which ends the script.
held=$(git ls-tree --name-only "$ref" -- "$snapshot")
if [ -z "$held" ]; then
  checks=$(git ls-tree --name-only "$ref" -- "$module")
  if [ -n "$checks" ]; then
    fail "origin/$base holds the growth check ($module) but no $snapshot."
  fi
  say "origin/$base has no $snapshot yet: this is the pull request that brings it. Passes."
  exit 0
fi

based="${RUNNER_TEMP:-${TMPDIR:-/tmp}}/policy-schema-v1.$(echo "$base" | tr -c 'A-Za-z0-9.\n-' '_').cedarschema"
git show "$ref:$snapshot" > "$based"
echo "Comparing the head's $schema with origin/$base's $snapshot"
POLICY_SCHEMA_BASE="$based" POLICY_SCHEMA_HEAD="$PWD/$schema" "$@"
