// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The listener workflow's path filter names everything purlis-core is built from (#10537).
//
// `one-login-proxy-listener.yml` compiles `purlis-core --all-targets` on a pull request that
// touches its `paths:`, and that list is written by hand. A crate it leaves out breaks that build
// on main and not on the pull request (#10474). So this asks Cargo which crates of the workspace
// purlis-core is built with, and fails naming each line the filter lacks:
//
// - each of those crates, whole, but for its own `tests/`, which only it builds; and purlis-core's
//   with them. A dev-dependency counts for purlis-core alone, whose tests the workflow builds. A
//   dependency for one platform counts on every one: the workflow runs on two;
// - `BUILD_FILES`, which every crate is built by;
// - each file outside its own crate that those crates' product code embeds (`include_str!`,
//   `include_bytes!`). What only a test embeds is left out: the window's stylesheets and the docs
//   are among it, and a change to one's text would start two 75-minute jobs that compile the same;
// - each module they take from outside their own crate by its path (`#[path]`), a test's too: it is
//   Rust the workflow compiles and lints;
// - each tracked file under a path outside its crate that a crate's `build.rs` names, as a string
//   that starts with `../`: purlis-core's embeds purlis's plugin that way (#10416).
//
// An embed written another way (a raw string, `include!`, a path a build script puts together) is
// not seen.
//
// The filter is read as the merge queue reads it (`ci-scope.mjs`), so a line that a later `!` line
// takes back counts as missing.
//
// Run by the `lint` job from the repository root: `node tools/listener-paths.mjs`.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { posix, relative } from "node:path";
import { fileURLToPath } from "node:url";

import { pullRequestPathsOf, workflowNeeded } from "./ci-scope.mjs";

const WORKFLOW = ".github/workflows/one-login-proxy-listener.yml";
const ROOT_CRATE = "purlis-core";
const BUILD_FILES = ["Cargo.lock", "Cargo.toml", "rust-toolchain.toml"];

/**
 * The folders of the workspace's crates that `root` and its tests are built with, its own among
 * them, sorted, from what `cargo metadata --no-deps` printed.
 */
export function builtWith(metadata, root) {
  const byName = new Map(metadata.packages.map((one) => [one.name, one]));
  if (!byName.has(root)) throw new Error(`the workspace has no ${root}`);
  const seen = new Set([root]);
  // A set's iteration also visits what is added to it on the way.
  for (const name of seen) {
    for (const dep of byName.get(name).dependencies) {
      const built = name === root || dep.kind !== "dev";
      if (dep.path && built && byName.has(dep.name)) seen.add(dep.name);
    }
  }
  return [...seen]
    .map((name) => relative(metadata.workspace_root, posix.dirname(byName.get(name).manifest_path)))
    .sort();
}

/** A Rust file that only a test build reads, by its name. */
const TEST_FILE = /(^|[/_])tests?(\.rs$|\/)/;
/** An attribute that leaves its item out of any build but a test's. */
const TEST_CFG = /^#\[cfg\((test|all\(([^()]+, )?test\b.*)\)\]/;
const EMBED = /include_(?:str|bytes)!\(\s*(concat!\(\s*env!\("CARGO_MANIFEST_DIR"\),\s*)?"([^"]+)"/g;

/** Whether the item at `index` of a Rust file, the one rustfmt puts at the margin, is a test's. */
function inATestsItem(text, index) {
  const lines = text.slice(0, index).split("\n");
  let item = lines.length - 1;
  while (item > 0 && !/^[a-z]/.test(lines[item])) item -= 1;
  for (let at = item - 1; at >= 0 && /^(#|\/\/)/.test(lines[at]); at -= 1)
    if (TEST_CFG.test(lines[at])) return true;
  return false;
}

/** The crate the file at `path` belongs to. */
const crateOf = (path) => path.split("/").slice(0, 2).join("/");

/** The modules outside its own crate that the Rust file at `path` takes by their path. */
export function modulesIn(path, text) {
  return [...text.matchAll(/^\s*#\[path\s*=\s*"([^"]+)"\]/gm)]
    .map(([, named]) => posix.join(posix.dirname(path), named))
    .filter((file) => !file.startsWith(`${crateOf(path)}/`));
}

/** The files and folders outside `crate` that its build script, `text`, names from its folder. */
export function generatedFrom(crate, text) {
  return [...text.matchAll(/"(\.\.\/[^"]+)"/g)]
    .map(([, named]) => posix.join(crate, named).replace(/\/$/, ""))
    .filter((path) => !path.startsWith(`${crate}/`));
}

/** The files outside its own crate that the product code of the Rust file at `path` embeds. */
export function embedsIn(path, text) {
  if (TEST_FILE.test(path)) return [];
  const crate = crateOf(path);
  return [...text.matchAll(EMBED)]
    .filter((found) => !inATestsItem(text, found.index))
    .map(([, fromCrate, named]) => posix.join(fromCrate ? crate : posix.dirname(path), named))
    .filter((file) => !file.startsWith(`${crate}/`));
}

/** Whether purlis-core's build reads `path` of `crate`: another crate's own tests it does not. */
const isBuilt = (crate, path) =>
  path.startsWith(`${crate}/`) &&
  (crate === `crates/${ROOT_CRATE}` || !path.startsWith(`${crate}/tests/`));

/**
 * The lines `filter` lacks: `<crate>/**` for each of `crates` with a tracked file (of `files`)
 * that would not start the workflow, the same for each of `folders`, and each of `others` that would
 * not.
 */
export function missing({ filter, crates, folders = [], files, others }) {
  if (filter === null) throw new Error("no pull_request paths filter could be read");
  const out = (path) => !workflowNeeded(filter, [path]);
  return [
    ...crates
      .filter((crate) => files.some((path) => isBuilt(crate, path) && out(path)))
      .map((crate) => `${crate}/**`),
    ...folders
      .filter((folder) => files.some((path) => path.startsWith(`${folder}/`) && out(path)))
      .map((folder) => `${folder}/**`),
    ...others.filter(out),
  ];
}

function main() {
  const run = (program, ...args) =>
    execFileSync(program, args, { encoding: "utf8", maxBuffer: 1 << 28 });
  const metadata = JSON.parse(
    run("cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"),
  );
  const crates = builtWith(metadata, ROOT_CRATE);
  const files = run("git", "ls-files", "--", ...crates).split("\n").filter(Boolean);
  const generated = crates
    .map((crate) => `${crate}/build.rs`)
    .filter((script) => files.includes(script))
    .flatMap((script) => generatedFrom(crateOf(script), readFileSync(script, "utf8")));
  const generatedFiles = generated.flatMap((path) => {
    const under = run("git", "ls-files", "--", path).split("\n").filter(Boolean);
    if (under.length === 0) throw new Error(`a build script names ${path}, which holds no file`);
    return under;
  });
  const folders = generated.filter((path) => !generatedFiles.includes(path));
  const outside = new Set([
    ...generated.filter((path) => !folders.includes(path)),
    ...files
      .filter((path) => path.endsWith(".rs") && crates.some((crate) => isBuilt(crate, path)))
      .flatMap((path) => {
        const text = readFileSync(path, "utf8");
        return [...embedsIn(path, text), ...modulesIn(path, text)];
      }),
  ]);
  const lacks = missing({
    filter: pullRequestPathsOf(readFileSync(WORKFLOW, "utf8")),
    crates,
    folders,
    files: [...files, ...generatedFiles],
    others: [...BUILD_FILES, ...[...outside].sort()],
  });
  for (const line of lacks)
    console.log(
      `::error file=${WORKFLOW},title=the listener's path filter::${ROOT_CRATE} is built from ${line} and the filter does not list it: add it to pull_request.paths`,
    );
  if (lacks.length > 0) process.exitCode = 1;
  else
    console.log(
      `the filter covers ${crates.length} crates, and ${outside.size} files and ${folders.length} folders outside them`,
    );
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
