// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **The remote parity job, split in two after one build** (#8822): what the halves run together is
// what the one job ran, nothing dropped and nothing twice, and the check branch protection requires
// still reads both. Run with `node --test tools/`.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { jobsOf, REQUIRED_CHECKS } from "./ci-push-jobs.mjs";

const ROOT = fileURLToPath(new URL("..", import.meta.url));
const ci = readFileSync(`${ROOT}.github/workflows/ci.yml`, "utf8");
const byId = new Map(jobsOf(ci).map((job) => [job.id, job]));

/**
 * The test runs `remote-parity` made before the split, at 7afc7e4fa3, word for word: the package,
 * the test binary and the filter of each `cargo nextest run`. Held here, not read from the
 * workflow, so a filter dropped there cannot also drop out of what it is measured against.
 */
const BEFORE_THE_SPLIT = [
  "purlis-core --test it test(/^a_remote_docker_pool_is_reached_over_ssh::/)",
  "purlis-core --test it test(/^a_remote_docker_pool_is_reached_over_tls::/)",
  "purlis-core --test it test(/^a_remote_docker_pool_is_reached_through_a_docker_context::/)",
  "purlis-core --test it test(/^a_remote_docker_pool_doctor_names_each_fault::/)",
  "purlis-core --test it test(/^a_remote_podman_pool_is_reached_over_ssh::/)",
  "purlis-core --test it test(/^an_ssh_runner_takes_a_new_version_beside_the_old::/)",
  "purlis-core --test it test(/^an_ssh_runner_host_outlives_the_sign_out_and_a_restart::/)",
  "purlis-core --test it test(/^(a_live_remote_chat_survives_the_faults_that_define_trust|a_missing_real_infra_fixture_fails_in_ci)::/)",
  "purlis-app --lib test(/::in_a_remote_docker_pool$/)",
];

/** What the routes half runs since the split, after what it ran then. */
const ADDED_TO_ROUTES = [
  // The drivers' conformance suite on a native SSH host (#10266).
  "purlis-core --test it test(/^every_driver_passes_one_conformance_suite::on_an_ssh_host::/)",
];

/** What the faults half runs since the split, after what it ran then. */
const ADDED_TO_FAULTS = [
  // A whole first send over SSH, cell by cell (#9340).
  "purlis-core --test it test(/^a_whole_first_send_reaches_a_remote_docker_pools_runner::/)",
];

const HALVES = ["remote-parity-routes", "remote-parity-faults"];

/**
 * What each archive the build makes holds, as `<package> <test binary>`: a run from an archive
 * names no package, so the archive it unpacks says which tests it can reach.
 */
function archivesOfTheBuild() {
  const build = byId.get("remote-parity-build");
  assert.ok(build, "no job remote-parity-build in ci.yml");
  const held = new Map();
  for (const m of build.text.matchAll(/cargo nextest archive .*?-p (\S+) (--lib|--test \S+) .*?--archive-file "\$RUNNER_TEMP\/remote-parity\/([\w.-]+)"/g)) {
    held.set(m[3], `${m[1]} ${m[2]}`);
  }
  assert.ok(held.size > 0, "the build makes no archive");
  return held;
}

/** Each `cargo nextest run` of a job, as `<package> <test binary> <filter>`. */
function runsOf(id) {
  const job = byId.get(id);
  assert.ok(job, `no job ${id} in ci.yml`);
  const held = archivesOfTheBuild();
  return job.text
    .split(/\n(?= {6}- )/)
    .filter((step) => step.includes("cargo nextest run"))
    .map((step) => {
      const archive = /--archive-file "\$RUNNER_TEMP\/remote-parity\/([\w.-]+)" \$FROM_ARCHIVE/.exec(step)?.[1];
      const filter = /\s-E '([^']+)'/.exec(step)?.[1];
      assert.ok(archive && held.has(archive), `a run in ${id} is not from an archive the build made:\n${step}`);
      assert.ok(filter, `a run in ${id} names no filter:\n${step}`);
      return `${held.get(archive)} ${filter}`;
    });
}

test("the two halves run every test the one remote parity job ran, and what was added since, none dropped and none twice", () => {
  const union = HALVES.flatMap(runsOf);
  assert.deepEqual([...union].sort(), [...BEFORE_THE_SPLIT, ...ADDED_TO_ROUTES, ...ADDED_TO_FAULTS].sort());
});

test("the routes half runs the SSH, TLS, context, doctor, Podman, install and host tests; the faults half the fault and behaviour suites", () => {
  assert.deepEqual(runsOf("remote-parity-routes"), [...BEFORE_THE_SPLIT.slice(0, 7), ...ADDED_TO_ROUTES]);
  assert.deepEqual(runsOf("remote-parity-faults"), [...BEFORE_THE_SPLIT.slice(7), ...ADDED_TO_FAULTS]);
});

test("each half runs on the one build, and compiles nothing of its own", () => {
  for (const id of HALVES) {
    const job = byId.get(id);
    assert.ok(job.needs.includes("remote-parity-build"), `${id} does not need the build`);
    assert.ok(!/\bcargo (build|nextest archive)\b/.test(job.text), `${id} builds`);
    assert.ok(runsOf(id).length > 0, `${id} runs no test`);
  }
});

test("the required check keeps its name, and reads the build and both halves", () => {
  const name = "parity against Docker on another machine, over SSH and TLS";
  assert.ok(REQUIRED_CHECKS.includes(name));
  const named = [...byId.values()].filter((job) => job.name === name);
  assert.deepEqual(named.map((job) => job.id), ["remote-parity"]);
  const [check] = named;
  for (const need of ["remote-parity-build", ...HALVES]) {
    assert.ok(check.reads.includes(need), `${name} does not read ${need}'s result`);
  }
});

test("each half brings up the machines it uses on its own runner", () => {
  const routes = byId.get("remote-parity-routes").text;
  for (const up of ["tests/remote-docker/up.sh", "tests/remote-podman/up.sh", "tests/ssh-runner/up.sh", "tests/ssh-runner/up-systemd.sh"]) {
    assert.ok(routes.includes(up), `the routes half does not run ${up}`);
  }
  const faults = byId.get("remote-parity-faults").text;
  for (const up of ["tests/remote-docker/up.sh", "tests/ssh-runner/up.sh", "tests/ssh-runner/up-systemd.sh"]) {
    assert.ok(faults.includes(up), `the faults half does not run ${up}`);
  }
  for (const id of HALVES) {
    assert.match(byId.get(id).text, /\n {4}runs-on: ubuntu-24\.04\n/, `${id} is not on a runner of its own`);
  }
});
