// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **`operator.yml`'s path filter covers the crates its kind run drives** (#8536). Run with
// `node --test tools/`.
//
// The kind job runs the desktop's side of a cluster runner from the root workspace: the tests
// `operator/e2e/kind.sh` names. A crate those tests reach into is driven whole by them (one
// `purlis_host::Hosting` serves through every module of the host), and so is every workspace
// crate it depends on, so a change anywhere in one must start the kind run. The filter named none
// of `crates/host/`, and a change to its relay reached `main` without a run on a cluster (#8488).
//
// What this reads: each root workspace test kind.sh runs, found in its package by name; the
// module that declares it, when it takes `use super::*`; the workspace crates either names as
// `crate::`; and their workspace dependencies, from their manifests. A new kind test, or a new
// import in one, fails here until the filter covers it.
//
// What this does not read: the crates the filter names file by file, which every kind test
// reaches into and whose cluster runner modules it lists: purlis-core, purlis-cli (the runner
// image's binary) and the app. Taking them whole would run the kind job on most pull requests.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { pullRequestPathsOf, workflowNeeded } from "./ci-scope.mjs";

const root = new URL("../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");

const WORKFLOW = read(".github/workflows/operator.yml");
const KIND = read("operator/e2e/kind.sh");

/** The packages the filter names file by file, and so not whole: see the head of this file. */
const NAMED_FILE_BY_FILE = new Set(["purlis-core", "purlis-cli", "purlis-app"]);

/** The `push` trigger's path filter, read as `ci-scope` reads the `pull_request` one. */
function pushPathsOf(text) {
  return pullRequestPathsOf(text.replace(/^ {2}pull_request:/m, "  not_this:").replace(/^ {2}push:/m, "  pull_request:"));
}

/** The root workspace's packages, by name: their folder and manifest. */
function workspacePackages() {
  const packages = new Map();
  const dirs = ["app/src-tauri", ...readdirSync(new URL("crates/", root)).map((dir) => `crates/${dir}`)];
  for (const dir of dirs) {
    let manifest;
    try {
      manifest = read(`${dir}/Cargo.toml`);
    } catch {
      continue;
    }
    const name = /^\[package\]\s*\n(?:(?!\[).*\n)*?name = "([^"]+)"/m.exec(manifest);
    if (name) packages.set(name[1], { dir, manifest });
  }
  return packages;
}

/** The Rust files of a package, its `src/` and `tests/`, by path from the repo's root. */
function rustFilesOf(dir) {
  return ["src", "tests"].flatMap((part) => {
    try {
      return readdirSync(new URL(`${dir}/${part}/`, root), { recursive: true })
        .filter((path) => path.endsWith(".rs"))
        .map((path) => `${dir}/${part}/${path}`);
    } catch {
      return [];
    }
  });
}

/**
 * The root workspace's tests kind.sh runs: each command's package (`-p`) and the file its filter
 * after `--` names (`behaviour::fresh_runner::` is `fresh_runner.rs`). The operator's own
 * (`--test`, in `operator/`) are under `operator/**`.
 */
function kindTests(script, packages) {
  const tests = [];
  for (const command of script.replace(/\\\n/g, " ").split("\n")) {
    if (!/\bcargo test\b/.test(command) || !command.includes('"$repo/Cargo.toml"')) continue;
    // A compile before the cluster is made runs no test (#10337).
    if (/ --no-run\b/.test(command)) continue;
    const pkg = / -p ([\w-]+)/.exec(command);
    const filter = / -- ([\w:]+)::\s/.exec(command);
    assert.ok(pkg && filter, `kind.sh runs a root workspace test with no package or filter to find it by: ${command.trim()}`);
    const name = filter[1].split("::").at(-1);
    const files = rustFilesOf(packages.get(pkg[1]).dir);
    const found = files.filter((path) => path.endsWith(`/${name}.rs`));
    assert.equal(found.length, 1, `kind.sh's test \`${name}\` is one file of ${pkg[1]}: ${found.join(", ") || "none"}`);
    const text = read(found[0]);
    // A test that takes its parent's names reaches what its parent names.
    const parent = /\buse super::/.test(text) ? files.find((path) => new RegExp(`\\bmod ${name};`).test(read(path))) : null;
    tests.push({ file: found[0], text: parent ? `${text}\n${read(parent)}` : text });
  }
  return tests;
}

/** The workspace packages a manifest depends on, outside its dev-dependencies. */
function workspaceDependencies(manifest, packages) {
  const out = [];
  let shipped = false;
  for (const line of manifest.split("\n")) {
    const section = /^\[([^\]]+)\]/.exec(line);
    if (section) shipped = /(^|\.)(build-)?dependencies$/.test(section[1]);
    const dep = shipped ? /^([\w-]+)\s*[.=]/.exec(line) : null;
    if (dep && packages.has(dep[1])) out.push(dep[1]);
  }
  return out;
}

test("every crate a kind test reaches into, and every crate it depends on, starts the kind run", () => {
  const packages = workspacePackages();
  const tests = kindTests(KIND, packages);
  assert.ok(tests.length >= 3, `kind.sh runs ${tests.length} root workspace tests`);
  const filters = { pull_request: pullRequestPathsOf(WORKFLOW), push: pushPathsOf(WORKFLOW) };
  const uncovered = new Set();
  for (const { file, text } of tests) {
    const named = [...packages.keys()].filter((pkg) => new RegExp(`\\b${pkg.replaceAll("-", "_")}::`).test(text));
    const reached = new Set();
    const walk = (pkg) => {
      if (NAMED_FILE_BY_FILE.has(pkg) || reached.has(pkg)) return;
      reached.add(pkg);
      workspaceDependencies(packages.get(pkg).manifest, packages).forEach(walk);
    };
    named.forEach(walk);
    for (const pkg of reached) {
      const { dir } = packages.get(pkg);
      for (const [trigger, patterns] of Object.entries(filters)) {
        const left = [`${dir}/Cargo.toml`, ...rustFilesOf(dir)].filter((path) => !workflowNeeded(patterns, [path]));
        if (left.length > 0) uncovered.add(`${trigger}: ${dir}, reached from ${file}, misses ${left.length} files, such as ${left[0]}`);
      }
    }
  }
  assert.deepEqual([...uncovered], [], "operator.yml's filter misses crates the kind run drives");
});

test("every cargo command kind.sh runs beside a cluster is compiled before the first cluster is made", () => {
  // purlis-app's tests, compiled beside the cluster, took the runner's memory (#10337). Each
  // stage's command, up to its `--`, is the very one compiled before `kind create cluster`, with
  // `--no-run` for a test, so the stage only runs it.
  const lines = KIND.replace(/\\\n/g, " ").split("\n");
  const cluster = lines.findIndex((line) => /\bkind create cluster\b/.test(line));
  assert.ok(cluster > 0, "kind.sh makes no kind cluster");
  const cargoOf = (line) => line.slice(line.indexOf("cargo ")).split(" -- ")[0].replace(/\s+/g, " ").trim();
  const commands = lines.map((line, at) => ({ line, at })).filter(({ line }) => /\bcargo (test|build)\b/.test(line));
  const before = new Set(commands.filter(({ at }) => at < cluster).map(({ line }) => cargoOf(line)));
  const after = commands.filter(({ at }) => at > cluster);
  assert.ok(after.length >= 6, `kind.sh runs ${after.length} cargo commands beside a cluster`);
  const missing = after
    .map(({ line }) => cargoOf(line))
    .map((command) => (command.startsWith("cargo test ") ? `${command} --no-run` : command))
    .filter((command) => !before.has(command));
  assert.deepEqual(missing, [], "kind.sh compiles these only once a cluster is up");
});

/** A function of kind.sh, from its name to the brace that closes it. */
function shellFunction(name) {
  const found = new RegExp(`^${name}\\(\\) \\{\\n[\\s\\S]*?^\\}$`, "m").exec(KIND);
  assert.ok(found, `kind.sh has no function ${name}`);
  return found[0];
}

test("Pool setup's clusters run beside the operator's tests, on a kubeconfig of their own", () => {
  const operator = shellFunction("operator_side");
  const setup = shellFunction("setup_side");
  assert.match(operator, /--test on_a_kind_cluster -- --ignored/);
  assert.doesNotMatch(operator, /kind create cluster/);
  for (const name of ["pool_setup_on_a_kind_cluster::", "an_older_cluster_operator_is_updated_on_a_kind_cluster::"]) {
    assert.ok(setup.includes(name), `${name} is not on Pool setup's side`);
    assert.equal(KIND.split(name).length, 2, `${name} runs once`);
  }
  // The operator's tests use the current context of theirs, which making a cluster changes.
  const own = setup.indexOf("KUBECONFIG=$sides/kubeconfig");
  assert.ok(own > 0 && own < setup.indexOf("kind create cluster"), "Pool setup's side makes its clusters in the other's kubeconfig");
  // A push to main runs no more than it did.
  const push = setup.indexOf('= push ]');
  assert.ok(push > setup.indexOf("pool_setup_on_a_kind_cluster::") && push < setup.indexOf("an_older_cluster_operator"));
});

/**
 * kind.sh's two sides run with these in their place, by its own functions and its own traps, with
 * `kind`, `docker` and `kubectl` that only write down what they were asked. `during` may act on
 * the process once both sides have started.
 */
async function sidesRun({ operator, setup, during }) {
  const dir = mkdtempSync(join(tmpdir(), "kind-sides-"));
  try {
    for (const program of ["kind", "docker", "kubectl"]) {
      writeFileSync(join(dir, program), `#!/bin/sh\necho "${program} $*" >>"$ASKED"\n`, { mode: 0o755 });
    }
    const traps = KIND.split("\n").filter((line) => /^trap /.test(line));
    const script = [
      "set -eu",
      'cluster=e2e context=kind-e2e registry=e2e-registry stage=start operator_pid= setup_pid=',
      'sides=$(mktemp -d "$DIR/sides.XXXXXX") helm_home=$(mktemp -d "$DIR/helm.XXXXXX") KUBECONFIG=$(mktemp "$DIR/kube.XXXXXX")',
      ...["step", "memory", "annotate", "stop_side", "say_setup_side", "end", "in_side", "run_sides"].map(shellFunction),
      ...traps,
      `operator_side() {\n${operator}\n}`,
      `setup_side() {\n${setup}\n}`,
      "run_sides",
      "echo both passed",
    ].join("\n");
    writeFileSync(join(dir, "script.sh"), script);
    const child = spawn("sh", [join(dir, "script.sh")], {
      env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, DIR: dir, ASKED: join(dir, "asked"), GITHUB_ACTIONS: "true", KEEP: "" },
    });
    let said = "";
    child.stdout.on("data", (data) => (said += data));
    child.stderr.on("data", (data) => (said += data));
    const ended = once(child, "close");
    const there = (name) => existsSync(join(dir, name));
    const pids = () => ["operator.pid", "setup.pid"].filter(there).map((name) => Number(readFileSync(join(dir, name), "utf8")));
    if (during) {
      while (pids().length < 2 || pids().includes(0)) await new Promise((next) => setTimeout(next, 50));
      during(child);
    }
    const [code] = await ended;
    const running = pids().filter((pid) => {
      try {
        process.kill(pid, 0);
        return true;
      } catch {
        return false;
      }
    });
    return { code, said, running, asked: there("asked") ? readFileSync(join(dir, "asked"), "utf8") : "", left: readdirSync(dir).filter((name) => /^(sides|helm|kube)\./.test(name)) };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

/** A program a side waits for, in a shell of its own as `tests-ran.sh` is, its pid written down. */
const hangs = (side) => `sh -c 'sleep 300 & echo $! >"$DIR/${side}.pid"; wait'`;
const CLUSTERS = ["e2e", "e2e-setup", "e2e-older"].map((name) => `kind delete cluster --name ${name}\n`);

function allGone({ running, asked, left }) {
  assert.deepEqual(running, [], "a side's processes still run");
  for (const gone of CLUSTERS) assert.ok(asked.includes(gone), `not asked: ${gone}`);
  assert.ok(asked.includes("docker rm -f e2e-registry"));
  assert.deepEqual(left, [], "files of the run are left");
}

test("both sides pass: Pool setup's log is said whole, after the operator's", async () => {
  const ran = await sidesRun({
    operator: 'step "the tests"\nsleep 1\necho the operator ends',
    setup: 'step "Pool setup"\necho setup one\necho setup two >&2',
  });
  assert.equal(ran.code, 0, ran.said);
  assert.match(ran.said, /the operator ends[\s\S]*--- Pool setup[\s\S]*setup one\nsetup two\n[\s\S]*both passed/);
  assert.doesNotMatch(ran.said, /::error/);
  allGone(ran);
});

test("Pool setup's side fails: its exit code, its stage and its log, and the operator's side is ended", async () => {
  const ran = await sidesRun({
    operator: `step "the tests"\n${hangs("operator")}`,
    setup: 'step "the older operator"\nuntil [ -s "$DIR/operator.pid" ]; do sleep 0.1; done\necho why it failed\n(exit 7)\necho never said',
  });
  assert.equal(ran.code, 7, ran.said);
  assert.match(ran.said, /why it failed/);
  assert.doesNotMatch(ran.said, /never said|both passed/);
  assert.match(ran.said, /::error [^\n]*stopped with 7::during: [^\n]*the older operator/);
  allGone(ran);
});

test("the operator's side fails while Pool setup's hangs: what it said is said, and it is ended", async () => {
  const ran = await sidesRun({
    operator: 'step "the tests"\nuntil [ -s "$DIR/setup.pid" ]; do sleep 0.1; done\n(exit 3)\necho never said',
    setup: `step "Pool setup"\necho as far as it got\n${hangs("setup")}`,
  });
  assert.equal(ran.code, 3, ran.said);
  assert.match(ran.said, /as far as it got/);
  assert.doesNotMatch(ran.said, /never said/);
  assert.match(ran.said, /::error [^\n]*stopped with 3::during: [^\n]*the tests/);
  allGone(ran);
});

for (const [signal, code] of [["SIGINT", 130], ["SIGTERM", 143]]) {
  test(`cancelled by ${signal}, both sides and their clusters go`, async () => {
    const ran = await sidesRun({
      operator: `step "the tests"\n${hangs("operator")}`,
      setup: `step "Pool setup"\necho as far as it got\n${hangs("setup")}`,
      during: (child) => child.kill(signal),
    });
    assert.equal(ran.code, code, ran.said);
    assert.match(ran.said, /as far as it got/);
    allGone(ran);
  });
}

test("the push filter is read from the push trigger, not the pull request's", () => {
  const text = "on:\n  pull_request:\n    paths:\n      - a/**\n  push:\n    paths:\n      - b/**\njobs:\n";
  assert.deepEqual(pushPathsOf(text), ["b/**"]);
});
