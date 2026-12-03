// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **A test suite built once runs in parts that cover all of it** (spec #7324, #8786). `ci.yml`
// builds a suite into a nextest archive in one job and runs it in a matrix of parts, each
// `--partition hash:<part>/<count>`. A part that is dropped from the matrix, or a count that
// does not match the matrix, runs a share of the tests and passes: nothing turns red. So every
// job that runs an archive is read here against the job that built it.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { jobsOf } from "./ci-push-jobs.mjs";

const CI = readFileSync(new URL("../.github/workflows/ci.yml", import.meta.url), "utf8");
const JOBS = jobsOf(CI);
const job = (id) => {
  const found = JOBS.find((it) => it.id === id);
  assert.ok(found, `ci.yml has no job \`${id}\``);
  return found;
};

/** The artifact a job uploads its archive as, when it builds one. */
const archiveUploaded = (it) =>
  /cargo nextest archive /.test(it.text)
    ? /actions\/upload-artifact@[\s\S]*?\n\s+name: (\S+)/.exec(it.text)?.[1]
    : undefined;
/** The artifact a job downloads, when it runs one. */
const archiveDownloaded = (it) => /actions\/download-artifact@[\s\S]*?\n\s+name: (\S+)/.exec(it.text)?.[1];
const matrixParts = (it) => /\n\s+part: \[([\d, ]+)\]/.exec(it.text)?.[1].split(",").map(Number);

const BUILDS = JOBS.filter(archiveUploaded);
const RUNS = JOBS.filter((it) => BUILDS.some((build) => archiveUploaded(build) === archiveDownloaded(it)));

test("each archive the workflow builds is run by a job of parts", () => {
  assert.deepEqual(
    BUILDS.map((it) => it.id),
    ["rust-build", "rust-build-app", "rust-build-app-e2e"],
  );
  for (const build of BUILDS) {
    const runs = RUNS.filter((it) => archiveDownloaded(it) === archiveUploaded(build));
    assert.equal(runs.length, 1, `\`${build.id}\`'s archive is run by one job of parts`);
  }
});

test("a job of parts waits for its archive and runs it only when the build passed", () => {
  for (const run of RUNS) {
    const build = BUILDS.find((it) => archiveUploaded(it) === archiveDownloaded(run));
    assert.ok(run.needs.includes(build.id), `\`${run.id}\` needs \`${build.id}\``);
    assert.match(run.if, new RegExp(`needs\\.${build.id}\\.result == 'success'`), run.id);
  }
});

test("the parts of an archive are 1 to N, and every partition of them is out of N", () => {
  for (const run of RUNS) {
    const parts = matrixParts(run);
    assert.ok(parts, `\`${run.id}\` is a matrix of parts`);
    assert.deepEqual(
      parts,
      parts.map((_, at) => at + 1),
      `\`${run.id}\`'s parts are 1 to ${parts.length}, none left out`,
    );
    const partitions = [...run.text.matchAll(/--partition (\S+(?: matrix\.part \}\}\S*)?)/g)].map((it) => it[1]);
    assert.ok(partitions.length > 0, `\`${run.id}\` partitions its archive`);
    for (const partition of partitions) {
      assert.equal(partition, `hash:\${{ matrix.part }}/${parts.length}`, `\`${run.id}\`: ${partition}`);
    }
  }
});

test("the app's e2e suite is built once, with the feature, and its parts run every lib test of it", () => {
  const build = job("rust-build-app-e2e");
  const archive = /cargo nextest archive ([^\n]*)/.exec(build.text)[1];
  assert.match(archive, /-p purlis-app /);
  assert.match(archive, /--features e2e /);
  assert.doesNotMatch(archive, /-p purlis-cli|--workspace/, "the e2e build is the app's alone, as it was");

  const parts = job("rust-app-e2e-parts");
  assert.deepEqual(matrixParts(parts), [1, 2]);
  const run = /cargo nextest run ([^\n]*)/.exec(parts.text)[1];
  assert.match(run, /--no-tests fail/, "a part that finds nothing to run is red");
  assert.match(run, /kind\(lib\)/, "the lib suite, as `--lib` ran before the split");
  assert.match(run, /not test\(\/::in_a_docker_pool\\\$\/\)/);
  assert.match(run, /quarantine\.mjs nextest/);
});

test("the e2e check keeps its name and its gating, now read from the build and both parts", () => {
  const check = job("rust-app-e2e");
  assert.equal(check.name, "rust tests (app, e2e feature)");
  assert.equal(check.if, "${{ !cancelled() && needs.changes.outputs.rust != 'false' }}");
  assert.deepEqual(check.needs, ["changes", "rust-build-app-e2e", "rust-app-e2e-parts"]);
  assert.deepEqual(check.reads, ["rust-build-app-e2e", "rust-app-e2e-parts"]);
  assert.doesNotMatch(check.text, /cargo /, "the check builds and runs nothing of its own");
  assert.ok(job("rust-checks").reads.includes("rust-app-e2e"), "the required check still reads it");
});
