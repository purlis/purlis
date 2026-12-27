// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **A Linux job that compiles the app's tests has the swap for it** (#7200, #10522). That compile
// is one rustc of over 12 GB on a 16 GB runner. The parity builds ran it without the swap the
// other jobs had, and their runners shut down with no test run and no error to read.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { jobsOf } from "./ci-push-jobs.mjs";

const CI = readFileSync(new URL("../.github/workflows/ci.yml", import.meta.url), "utf8");
const SWAP = "uses: ./.github/actions/build-swap";
// A run of an archive (`--archive-file` on `nextest run`) compiles nothing, and names no package.
const COMPILES = /cargo nextest (?:archive|run) [^\n]*-p purlis-app\b/;

const compiling = jobsOf(CI).filter((job) => /^ {4}runs-on: ubuntu-/m.test(job.text) && COMPILES.test(job.text));

test("the Linux jobs that compile the app's tests are found", () => {
  assert.deepEqual(
    compiling.map((job) => job.id),
    ["rust-build-app", "rust-build-app-e2e", "forgeroute", "parity", "remote-parity-build"],
  );
});

for (const job of compiling) {
  test(`${job.id} has its swap before it compiles the app's tests`, () => {
    const swap = job.text.indexOf(SWAP);
    assert.ok(swap >= 0, `\`${job.id}\` has no build-swap step`);
    assert.ok(swap < job.text.search(COMPILES), `\`${job.id}\` compiles before its swap`);
  });
}

// The operator's kind job compiles them inside its script, which the pattern above cannot see. Its
// runner shut down twice on 2026-12-27 in that compile.
test("the operator's kind job has its swap before the script that compiles the app's tests", () => {
  const script = readFileSync(new URL("../operator/e2e/kind.sh", import.meta.url), "utf8");
  assert.match(script, /^cargo test [^\n]*-p purlis-app --lib --no-run$/m);
  const operator = readFileSync(new URL("../.github/workflows/operator.yml", import.meta.url), "utf8");
  const kind = jobsOf(operator).find((job) => job.id === "kind").text;
  const swap = kind.indexOf(SWAP);
  assert.ok(swap >= 0, "`kind` has no build-swap step");
  assert.ok(swap < kind.indexOf("run: operator/e2e/kind.sh"), "`kind` compiles before its swap");
});
