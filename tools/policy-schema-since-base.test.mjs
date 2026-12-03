// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The policy schema against the base branch's snapshot (#7769, Q339.10). Run with
// `node --test tools/`.
//
// The script runs against a stand-in `git` put first on PATH: the branches `origin` has and the
// files each holds are the test's, so nothing is fetched. The test command it runs is a stand-in
// too, which records what it was handed and exits as the test says.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const script = join(dirname(fileURLToPath(import.meta.url)), "policy-schema-since-base.sh");
const SNAPSHOT = "docs/policy/schema-v1.cedarschema";
const SCHEMA = "crates/purlis-core/src/policy/schema.cedarschema";
const MODULE = "crates/purlis-core/src/policy/growth.rs";

// `branches`: each branch `origin` has, with the snapshot it holds, or null for one from before
// the growth check (neither the snapshot nor the module), or `{ module: true }` for one that
// holds the module and not the snapshot. `fetched`: whether the branch is already fetched.
// `exit`: what the test command exits with.
function run(base, { branches = {}, fetched = false, exit = 0 } = {}) {
  const root = mkdtempSync(join(tmpdir(), "policy-schema-since-base-"));
  const bin = join(root, "bin");
  const files = join(root, "files");
  mkdirSync(bin);
  mkdirSync(files);
  const log = join(root, "git.log");
  const ran = join(root, "ran");
  for (const [branch, held] of Object.entries(branches)) {
    mkdirSync(join(files, branch));
    if (typeof held === "string") writeFileSync(join(files, branch, "snapshot"), held);
    if (typeof held === "string" || held?.module) writeFileSync(join(files, branch, "module"), "");
  }
  const write = (name, body) => {
    writeFileSync(join(bin, name), `#!/bin/sh\n${body}\n`);
    chmodSync(join(bin, name), 0o755);
  };
  write(
    "git",
    `echo "git $*" >> "${log}"
branch_of() { b="\${1#refs/remotes/origin/}"; echo "\${b%%:*}"; }
case "$1" in
  rev-parse) ${fetched ? "exit 0" : "exit 1"} ;;
  fetch) [ -d "${files}/$(branch_of "\${6#+refs/heads/}")" ] || { echo "fatal: couldn't find remote ref" >&2; exit 128; } ;;
  ls-tree)
    b=$(branch_of "$3")
    [ -d "${files}/$b" ] || { echo "fatal: Not a valid object name $3" >&2; exit 128; }
    case "$5" in
      ${SNAPSHOT}) [ -e "${files}/$b/snapshot" ] && echo "$5" ;;
      ${MODULE}) [ -e "${files}/$b/module" ] && echo "$5" ;;
    esac
    exit 0 ;;
  show) cat "${files}/$(branch_of "$2")/snapshot" ;;
  *) exit 9 ;;
esac`,
  );
  write(
    "the-test",
    `{ echo "$POLICY_SCHEMA_HEAD"; cat "$POLICY_SCHEMA_BASE"; } > "${ran}"; exit ${exit}`,
  );
  const result = spawnSync("bash", [script, base, "the-test"], {
    encoding: "utf8",
    env: { ...process.env, PATH: `${bin}:${process.env.PATH}`, RUNNER_TEMP: root },
  });
  return {
    status: result.status,
    stdout: result.stdout,
    stderr: result.stderr,
    git: existsSync(log) ? readFileSync(log, "utf8") : "",
    ran: existsSync(ran) ? readFileSync(ran, "utf8").split("\n") : null,
  };
}

test("a base with no snapshot and no growth check says so and passes without running the test", () => {
  const out = run("main", { branches: { main: null } });
  assert.equal(out.status, 0, out.stderr);
  assert.match(
    out.stdout,
    /::notice title=Policy schema from the base branch::origin\/main has no docs\/policy\/schema-v1\.cedarschema yet/,
  );
  assert.equal(out.ran, null);
});

test("a base that holds the growth check and no snapshot fails", () => {
  const out = run("main", { branches: { main: { module: true } } });
  assert.equal(out.status, 1);
  assert.match(out.stdout, /::error title=Policy schema from the base branch::origin\/main holds the growth check/);
  assert.equal(out.ran, null);
});

test("a base branch git cannot fetch fails, never passes", () => {
  const out = run("gone", { branches: {} });
  assert.notEqual(out.status, 0);
  assert.equal(out.ran, null);
  assert.doesNotMatch(out.stdout, /Passes/);
});

test("the base branch is fetched, and its snapshot and the head's schema are what the test reads", () => {
  const out = run("m75-policy", { branches: { "m75-policy": "entity Plane;\n", main: "other" } });
  assert.equal(out.status, 0, out.stderr);
  assert.match(
    out.git,
    /git fetch --quiet --no-tags --depth=1 origin \+refs\/heads\/m75-policy:refs\/remotes\/origin\/m75-policy/,
  );
  assert.match(out.git, new RegExp(`git show refs/remotes/origin/m75-policy:${SNAPSHOT}`));
  assert.ok(out.ran[0].endsWith(SCHEMA), out.ran[0]);
  assert.equal(out.ran[1], "entity Plane;");
});

test("a base branch already fetched is fetched again, so a ref the pull request's code left is never read", () => {
  const out = run("main", { branches: { main: "x" }, fetched: true });
  assert.equal(out.status, 0, out.stderr);
  assert.match(
    out.git,
    /git fetch --quiet --no-tags --depth=1 origin \+refs\/heads\/main:refs\/remotes\/origin\/main/,
  );
  assert.ok(
    out.git.indexOf("git fetch") < out.git.indexOf("git ls-tree"),
    `the fetch comes before anything is read: ${out.git}`,
  );
});

test("a problem the test finds fails the step", () => {
  const out = run("main", { branches: { main: "x" }, exit: 101 });
  assert.equal(out.status, 101);
});

test("with no base branch or no test command, it refuses", () => {
  assert.equal(spawnSync("bash", [script], { encoding: "utf8" }).status, 2);
  assert.equal(spawnSync("bash", [script, "main"], { encoding: "utf8" }).status, 2);
});
