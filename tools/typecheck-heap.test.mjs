// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The app's type-check runs under a smaller heap in `npm run typecheck` than in `npm run build`
// (#9520), so growth fails a pull request's type-check before it fails a build. This holds the
// two limits apart; the type-check itself is the measurement (`docs/development.md`). Run with
// `node --test tools/`.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const { scripts } = JSON.parse(
  readFileSync(new URL("../app/package.json", import.meta.url), "utf8"),
);

/** The heap, in MB, that a script gives the app's own type-check, which is its first command. */
function heapOf(name) {
  const [first] = scripts[name].split(" && ");
  const limit = first.match(
    /^node --max-old-space-size=(\d+) node_modules\/typescript\/bin\/tsc( --noEmit)?$/,
  );
  assert.ok(limit, `\`${name}\` starts with the app's tsc under a heap limit, not: ${first}`);
  return Number(limit[1]);
}

test("the type-check's heap budget leaves the build at least 1 GB of room", () => {
  const budget = heapOf("typecheck");
  const limit = heapOf("build");
  assert.ok(
    budget + 1024 <= limit,
    `typecheck allows ${budget} MB and build ${limit} MB: raise the build's limit first`,
  );
});

test("the build's limit fits GitHub's macOS runner, which has 7 GB", () => {
  assert.ok(heapOf("build") <= 6144);
});
