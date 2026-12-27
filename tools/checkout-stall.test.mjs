// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **A stalled checkout ends, and is tried again.** git waits for ever on a transfer that stops
// partway, and `actions/checkout` tries again only once git has failed. On 2026-12-26 such stalls
// held required jobs to their time limits, and the merge queue dropped the pull requests.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

for (const workflow of ["ci", "docs", "stories"]) {
  test(`${workflow}.yml gives every git a limit on a stalled transfer`, () => {
    const text = readFileSync(new URL(`../.github/workflows/${workflow}.yml`, import.meta.url), "utf8");
    // The workflow's own `env:`, which every job and step gets: the lines indented under it.
    const env = /^env:\n((?:(?: {2}.*)?\n)+)/m.exec(text)?.[1] ?? "";
    assert.match(env, /^ {2}GIT_HTTP_LOW_SPEED_LIMIT: "[1-9]\d*"$/m);
    const seconds = Number(/^ {2}GIT_HTTP_LOW_SPEED_TIME: "(\d+)"$/m.exec(env)?.[1]);
    // Over what 99 in 100 whole checkouts take (135 s), and low enough that the scope job, which
    // has 5 minutes, still has time for a second try (about 70 s).
    assert.ok(seconds > 135 && seconds <= 200, `GIT_HTTP_LOW_SPEED_TIME is ${seconds}`);
  });
}
