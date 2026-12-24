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
import { readdirSync, readFileSync } from "node:fs";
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

test("the push filter is read from the push trigger, not the pull request's", () => {
  const text = "on:\n  pull_request:\n    paths:\n      - a/**\n  push:\n    paths:\n      - b/**\njobs:\n";
  assert.deepEqual(pushPathsOf(text), ["b/**"]);
});
