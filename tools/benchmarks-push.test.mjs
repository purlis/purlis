// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **The writers to the `benchmarks` branch** (#8014): ci.yml's bench-record, stress.yml's
// stress-record and budget-run.yml's budget-record each commit a point there through
// github-action-benchmark, and push it with `tools/benchmarks-push.sh`, which fetches and
// rebases onto a point another writer pushed meanwhile. Run with `node --test tools/`.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";

import { jobLines } from "./workflow-jobs.mjs";

const SCRIPT = fileURLToPath(new URL("./benchmarks-push.sh", import.meta.url));
const workflows = new URL("../.github/workflows/", import.meta.url);
const ENV = {
  ...process.env,
  GIT_AUTHOR_NAME: "t",
  GIT_AUTHOR_EMAIL: "t@example.invalid",
  GIT_COMMITTER_NAME: "t",
  GIT_COMMITTER_EMAIL: "t@example.invalid",
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_NOSYSTEM: "1",
  WAIT: "0",
};
const git = (cwd, ...args) => execFileSync("git", args, { cwd, env: ENV, encoding: "utf8" }).trim();

/** A remote with a `benchmarks` branch, and `n` clones of it, each on its own `benchmarks`. */
function rig(n) {
  const root = mkdtempSync(join(tmpdir(), "benchmarks-push-"));
  const remote = join(root, "remote.git");
  git(root, "init", "-q", "--bare", "-b", "main", remote);
  const seed = join(root, "seed");
  git(root, "init", "-q", "-b", "benchmarks", seed);
  git(seed, "commit", "-q", "--allow-empty", "-m", "benchmarks");
  git(seed, "push", "-q", remote, "benchmarks");
  const clones = Array.from({ length: n }, (_, i) => {
    const dir = join(root, `writer-${i}`);
    git(root, "clone", "-q", "-b", "benchmarks", remote, dir);
    return dir;
  });
  return { remote, clones };
}
/** `n` more clones of a rig's remote. */
rig.more = (remote, n) =>
  Array.from({ length: n }, () => {
    const dir = mkdtempSync(join(tmpdir(), "benchmarks-writer-"));
    git(dir, "clone", "-q", "-b", "benchmarks", remote, ".");
    return dir;
  });

/** A point committed on the clone's `benchmarks`, as the action leaves it with auto-push off. */
function point(dir, file, text) {
  mkdirSync(join(dir, file, ".."), { recursive: true });
  writeFileSync(join(dir, file), text);
  git(dir, "add", file);
  git(dir, "commit", "-q", "-m", `add ${file}`);
}

const push = (dir) => spawnSync("bash", [SCRIPT], { cwd: dir, env: ENV, encoding: "utf8" });
const remoteFile = (remote, file) => git(remote, "show", `benchmarks:${file}`);

test("a point pushed after another writer's lands on top of it, and both are kept", () => {
  const { remote, clones } = rig(2);
  const [ci, budget] = clones;
  point(ci, "bench/data.js", "ci's point\n");
  point(budget, "macos-max/data.js", "budget's point\n");
  assert.equal(push(ci).status, 0);
  const late = push(budget);
  assert.equal(late.status, 0, late.stdout + late.stderr);
  assert.equal(remoteFile(remote, "bench/data.js"), "ci's point");
  assert.equal(remoteFile(remote, "macos-max/data.js"), "budget's point");
  assert.equal(git(remote, "rev-list", "--count", "benchmarks"), "3", "the root and one commit each");
});

/** github-action-benchmark's `data.js`, as v1.22.2 writes it: its entries by name, each a list of points. */
const dataJs = (entries, lastUpdate) =>
  `window.BENCHMARK_DATA = ${JSON.stringify({ lastUpdate, repoUrl: "https://github.com/purlis/purlis", entries }, null, 2)}`;
const entry = (sha, date, value) => ({
  commit: { id: sha },
  date,
  tool: "customSmallerIsBetter",
  benches: [{ name: "case", unit: "ms", value }],
});
const remoteData = (remote, file) =>
  JSON.parse(remoteFile(remote, file).replace(/^window\.BENCHMARK_DATA = /, ""));

test("two runs' points to the same data set both land, each name's points in the order they were taken", () => {
  const { remote, clones } = rig(1);
  const [seed] = clones;
  const old = entry("a0", 1000, 1);
  point(seed, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [old] }, 1000));
  assert.equal(push(seed).status, 0);
  const [ubuntu, macos, again] = rig.more(remote, 3);
  // Two legs of one run, and a later run's ubuntu leg that pushes before the first run's.
  point(ubuntu, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [old, entry("b1", 2000, 2)] }, 2000));
  point(macos, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [old], "stress (macos-latest)": [entry("b1", 2100, 3)] }, 2100));
  point(again, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [old, entry("c2", 3000, 4)] }, 3000));
  for (const dir of [again, macos, ubuntu]) {
    const run = push(dir);
    assert.equal(run.status, 0, run.stdout + run.stderr);
  }
  const data = remoteData(remote, "stress/data.js");
  assert.deepEqual(
    data.entries["stress (ubuntu-24.04)"].map((e) => e.commit.id),
    ["a0", "b1", "c2"],
  );
  assert.deepEqual(data.entries["stress (macos-latest)"].map((e) => e.commit.id), ["b1"]);
  assert.equal(data.lastUpdate, 3000);
  assert.equal(git(remote, "rev-list", "--count", "benchmarks"), "5", "the root, the seed and one commit each");
});

test("the later point pushed last carries its own lastUpdate over the branch's earlier one", () => {
  const { remote, clones } = rig(1);
  const [seed] = clones;
  const old = entry("a0", 1000, 1);
  point(seed, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [old] }, 1000));
  assert.equal(push(seed).status, 0);
  const [early, late] = rig.more(remote, 2);
  point(early, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [old, entry("b1", 2000, 2)] }, 2000));
  point(late, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [old, entry("c2", 3000, 3)] }, 3000));
  for (const dir of [early, late]) {
    const run = push(dir);
    assert.equal(run.status, 0, run.stdout + run.stderr);
  }
  const data = remoteData(remote, "stress/data.js");
  assert.deepEqual(data.entries["stress (ubuntu-24.04)"].map((e) => e.commit.id), ["a0", "b1", "c2"]);
  assert.equal(data.lastUpdate, 3000);
});

/** A remote whose `stress/data.js` holds `points`, and `n` writers cloned from it. */
function seeded(points, n) {
  const { remote, clones } = rig(1);
  const [seed] = clones;
  point(seed, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": points }, points.at(-1).date));
  assert.equal(push(seed).status, 0);
  return { remote, seed, writers: rig.more(remote, n) };
}
const ids = (remote) => remoteData(remote, "stress/data.js").entries["stress (ubuntu-24.04)"].map((e) => e.commit.id);

test("a point the later writer trimmed stays gone after the merge", () => {
  const [a0, b1] = [entry("a0", 1000, 1), entry("b1", 2000, 2)];
  const { remote, writers } = seeded([a0, b1], 2);
  const [first, trimming] = writers;
  point(first, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [a0, b1, entry("c2", 3000, 3)] }, 3000));
  // The action's `max-items-in-chart` drops the oldest point as it appends its own.
  point(trimming, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [b1, entry("d3", 4000, 4)] }, 4000));
  for (const dir of [first, trimming]) {
    const run = push(dir);
    assert.equal(run.status, 0, run.stdout + run.stderr);
  }
  assert.deepEqual(ids(remote), ["b1", "c2", "d3"]);
});

test("a point removed from the branch by hand is not brought back by a writer that still had it", () => {
  const [a0, b1] = [entry("a0", 1000, 1), entry("b1", 2000, 2)];
  const { remote, seed, writers } = seeded([a0, b1], 1);
  const [behind] = writers;
  point(seed, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [b1] }, 2000));
  assert.equal(push(seed).status, 0);
  point(behind, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [a0, b1, entry("c2", 3000, 3)] }, 3000));
  const run = push(behind);
  assert.equal(run.status, 0, run.stdout + run.stderr);
  assert.deepEqual(ids(remote), ["b1", "c2"]);
});

test("a data set emptied by hand stays purged: only the points added since come back", () => {
  const [a0, b1] = [entry("a0", 1000, 1), entry("b1", 2000, 2)];
  const { remote, seed, writers } = seeded([a0, b1], 1);
  const [behind] = writers;
  point(seed, "stress/data.js", "");
  assert.equal(push(seed).status, 0);
  point(behind, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [a0, b1, entry("c2", 3000, 3)] }, 3000));
  const run = push(behind);
  assert.equal(run.status, 0, run.stdout + run.stderr);
  assert.deepEqual(ids(remote), ["c2"]);
});

test("a point with no date is refused with one error naming the file and the point, and the branch keeps the first", () => {
  const a0 = entry("a0", 1000, 1);
  const { remote, writers } = seeded([a0], 2);
  const [first, undated] = writers;
  point(first, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [a0, entry("b1", 2000, 2)] }, 2000));
  const { date: _, ...noDate } = entry("c2", 3000, 3);
  point(undated, "stress/data.js", dataJs({ "stress (ubuntu-24.04)": [a0, noDate] }, 3000));
  assert.equal(push(first).status, 0);
  const late = push(undated);
  assert.notEqual(late.status, 0);
  assert.equal(late.stdout.match(/::error/g)?.length, 1, `one error, not one each from the driver and the script:\n${late.stdout}`);
  assert.match(late.stdout, /::error title=[^:]+::.*stress\/data\.js.*c2.*date/);
  assert.deepEqual(ids(remote), ["a0", "b1"]);
});

test("a same-set clash that is not benchmark data is one error naming the file, and the first stays", () => {
  const { remote, clones } = rig(2);
  const [one, two] = clones;
  point(one, "stress/data.js", "one\n");
  point(two, "stress/data.js", "two\n");
  assert.equal(push(one).status, 0);
  const late = push(two);
  assert.notEqual(late.status, 0);
  assert.match(late.stdout, /::error title=[^:]+::.*stress\/data\.js/);
  assert.equal(remoteFile(remote, "stress/data.js"), "one");
});

test("a rebase that fails without a clash is one error too, not a bare exit", () => {
  const { clones } = rig(2);
  const [one, two] = clones;
  point(one, "bench/data.js", "one\n");
  point(two, "macos-max/data.js", "two\n");
  assert.equal(push(one).status, 0);
  writeFileSync(join(two, "macos-max/data.js"), "an edit left in the work tree\n");
  const late = push(two);
  assert.notEqual(late.status, 0);
  assert.match(late.stdout, /::error title=Benchmark point not recorded::.*rebase/);
});

test("the token reaches git through its environment, never its arguments", () => {
  const { remote, clones } = rig(2);
  const [one, two] = clones;
  point(one, "bench/data.js", "one\n");
  point(two, "macos-max/data.js", "two\n");
  assert.equal(push(one).status, 0);
  const shim = mkdtempSync(join(tmpdir(), "git-shim-"));
  const log = join(shim, "argv");
  const real = execFileSync("sh", ["-c", "command -v git"], { encoding: "utf8" }).trim();
  writeFileSync(join(shim, "git"), `#!/bin/sh\nprintf '%s\\n' "$*" >> '${log}'\nexec '${real}' "$@"\n`, { mode: 0o755 });
  const token = "a-test-token-for-the-shim";
  const run = spawnSync("bash", [SCRIPT], {
    cwd: two,
    env: { ...ENV, TOKEN: token, PATH: `${shim}:${process.env.PATH}` },
    encoding: "utf8",
  });
  assert.equal(run.status, 0, run.stdout + run.stderr);
  assert.equal(remoteFile(remote, "macos-max/data.js"), "two");
  const argv = readFileSync(log, "utf8");
  assert.match(argv, /^push /m, "the shim saw the push");
  const auth = Buffer.from(`x-access-token:${token}`).toString("base64");
  assert.ok(!argv.includes(token) && !argv.includes(auth), argv);
});

// ---- The workflows ----

const all = readdirSync(workflows).filter((f) => f.endsWith(".yml"));
const benchmarkSteps = (lines) => {
  const steps = [];
  for (const line of lines) {
    if (/^ {6}- /.test(line)) steps.push([line]);
    else if (steps.length) steps.at(-1).push(line);
  }
  return steps;
};

test("every point for the benchmarks branch is committed by the action and pushed by the script", () => {
  const writers = [];
  for (const file of all) {
    for (const [job, lines] of jobLines(readFileSync(new URL(file, workflows), "utf8"))) {
      const steps = benchmarkSteps(lines);
      const records = steps.filter((s) => s.some((l) => l.includes("uses: benchmark-action/github-action-benchmark@")));
      if (records.length === 0) continue;
      writers.push(`${file} ${job}`);
      for (const step of records) {
        assert.ok(step.some((l) => l.trim() === "gh-pages-branch: benchmarks"), `${file} ${job} writes another branch`);
        assert.ok(step.some((l) => l.trim() === "auto-push: false"), `${file} ${job}: the action pushes on its own`);
      }
      const last = steps.indexOf(records.at(-1));
      const pusher = steps.findIndex((s) => s.some((l) => l.includes("tools/benchmarks-push.sh")));
      assert.ok(pusher > last, `${file} ${job}: no push after its last record`);
    }
  }
  assert.deepEqual(writers.sort(), ["budget-run.yml budget-record", "ci.yml bench-record", "stress.yml stress-record"]);
});
