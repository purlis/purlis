// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **`operator.yml`'s path filter covers what its kind run drives** (#8536). Run with
// `node --test tools/`.
//
// The kind job runs the desktop's side of a cluster runner from the root workspace: the tests
// `operator/e2e/kind.sh` names. A crate those tests reach into is driven whole by them (one
// `purlis_host::Hosting` serves through every module of the host), so a change anywhere in it
// must start the kind run. The filter named none of `crates/host/`, and a change to its relay
// reached `main` without a run on a cluster (#8488). The tests are read from kind.sh and the
// crates from their text, so a new test or a new import cannot slip past the filter.
//
// purlis-core alone is named file by file: every kind test reaches into it, and the filter lists
// its cluster runner's modules, as the run of every pull request that touches the core would
// otherwise wait on a cluster.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

import { pullRequestPathsOf, workflowNeeded } from "./ci-scope.mjs";

const root = new URL("../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");

const WORKFLOW = read(".github/workflows/operator.yml");
const KIND = read("operator/e2e/kind.sh");

/** The crate the filter names file by file, and why: see the head of this file. */
const NAMED_FILE_BY_FILE = new Set(["purlis_core"]);

/** The `push` trigger's path filter, read as the `pull_request` one is. */
function pushPathsOf(text) {
  return pullRequestPathsOf(text.replace(/^ {2}pull_request:/m, "  not_this:").replace(/^ {2}push:/m, "  pull_request:"));
}

/**
 * The root workspace's tests kind.sh runs, by the filter after `--` (`behaviour::fresh_runner::`
 * names `fresh_runner.rs`): the operator's own (`--test`, in `operator/`) are under `operator/**`.
 */
function kindTests(script) {
  const commands = script.replace(/\\\n/g, " ").split("\n");
  const names = [];
  for (const command of commands) {
    if (!/cargo test .*--manifest-path "\$repo\/Cargo\.toml"/.test(command)) continue;
    const filter = / -- ([\w:]+)::\s/.exec(command);
    assert.ok(filter, `a root workspace test in kind.sh has no filter to name its file: ${command.trim()}`);
    names.push(filter[1].split("::").at(-1));
  }
  return names;
}

/** The repo's Rust files under `dirs`, by path. */
function rustFiles(dirs) {
  return dirs.flatMap((dir) =>
    readdirSync(new URL(dir, root), { recursive: true })
      .filter((path) => path.endsWith(".rs"))
      .map((path) => `${dir}${path}`),
  );
}

/** The root workspace's crates under `crates/`, by the name Rust code calls them. */
function workspaceCrates() {
  const crates = new Map();
  for (const dir of readdirSync(new URL("crates/", root))) {
    let manifest;
    try {
      manifest = read(`crates/${dir}/Cargo.toml`);
    } catch {
      continue;
    }
    const name = /^\[package\][^[]*?^name = "([^"]+)"/m.exec(manifest);
    if (name) crates.set(name[1].replaceAll("-", "_"), `crates/${dir}`);
  }
  return crates;
}

test("kind.sh's tests are each found, so none is left out of what the filter must cover", () => {
  const sources = rustFiles(["crates/", "app/src-tauri/src/"]);
  const names = kindTests(KIND);
  assert.ok(names.length >= 3, `kind.sh runs ${names.length} root workspace tests`);
  for (const name of names) {
    const found = sources.filter((path) => path.endsWith(`/${name}.rs`));
    assert.equal(found.length, 1, `kind.sh's test \`${name}\` is in one file: ${found.join(", ") || "none"}`);
  }
});

test("every crate a kind test reaches into starts the kind run on any change to it", () => {
  const sources = rustFiles(["crates/", "app/src-tauri/src/"]);
  const crates = workspaceCrates();
  const filters = { pull_request: pullRequestPathsOf(WORKFLOW), push: pushPathsOf(WORKFLOW) };
  const missing = new Set();
  for (const name of kindTests(KIND)) {
    const file = sources.find((path) => path.endsWith(`/${name}.rs`));
    const text = read(file);
    for (const [crate, dir] of crates) {
      if (NAMED_FILE_BY_FILE.has(crate) || !new RegExp(`\\b${crate}::`).test(text)) continue;
      // Its manifest and every Rust file of it: the whole crate.
      const files = readdirSync(new URL(`${dir}/`, root), { recursive: true })
        .filter((path) => path.endsWith(".rs"))
        .map((path) => `${dir}/${path}`);
      for (const [trigger, patterns] of Object.entries(filters)) {
        const left = [`${dir}/Cargo.toml`, ...files].filter((path) => !workflowNeeded(patterns, [path]));
        if (left.length > 0) missing.add(`${trigger}: ${dir}, used by ${file}, misses ${left.length} files, such as ${left[0]}`);
      }
    }
  }
  assert.deepEqual([...missing], [], "operator.yml's filter misses crates the kind run drives");
});

test("the filter's reading of a crate it names whole, and of one it does not", () => {
  const patterns = ["crates/host/**", "crates/purlis-core/src/runnerlink*"];
  assert.equal(workflowNeeded(patterns, ["crates/host/src/relay.rs"]), true);
  assert.equal(workflowNeeded(patterns, ["crates/host/src/routing/tests.rs"]), true);
  assert.equal(workflowNeeded(patterns, ["crates/purlis-core/src/runnerlink.rs"]), true);
  assert.equal(workflowNeeded(patterns, ["crates/purlis-core/src/chat.rs"]), false);
  assert.deepEqual(pushPathsOf("on:\n  pull_request:\n    paths:\n      - a/**\n  push:\n    paths:\n      - b/**\njobs:\n"), ["b/**"]);
});
