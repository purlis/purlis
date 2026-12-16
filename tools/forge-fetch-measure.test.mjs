// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// `forge-fetch-measure.sh` against a repository on disk (#9341). Its first run on a runner passed
// with every number zero: git refused the fetch's arguments and the script went on.

import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { randomBytes } from "node:crypto";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

const script = fileURLToPath(new URL("./forge-fetch-measure.sh", import.meta.url));
const git = execFileSync("sh", ["-c", "command -v git"], { encoding: "utf8" }).trim();

let root;

before(() => {
  root = mkdtempSync(join(tmpdir(), "forge-fetch-measure-"));
  execFileSync(git, ["init", "--quiet", "--bare", join(root, "forge")]);
  // `fast-import` writes unsigned commits whatever the machine's config says, and enough objects
  // that the fetch keeps a pack.
  const stream = [];
  for (let i = 1; i <= 60; i++) {
    stream.push(
      Buffer.from(`commit refs/heads/main\ncommitter t <t@example.invalid> ${1700000000 + i} +0000\ndata 1\nc\n`),
      Buffer.from(`M 644 inline f${i}\ndata 40000\n`),
      randomBytes(40000),
      Buffer.from("\n"),
    );
  }
  execFileSync(git, ["-C", join(root, "forge"), "fast-import", "--quiet"], { input: Buffer.concat(stream) });
  execFileSync(git, ["-C", join(root, "forge"), "symbolic-ref", "HEAD", "refs/heads/main"]);
});

after(() => rmSync(root, { recursive: true, force: true }));

/** Runs the script; `onFirstFetch` is shell run in place of, or before, the measured fetch. */
function measure(name, onFirstFetch) {
  const out = join(root, name);
  mkdirSync(out);
  const env = { ...process.env };
  if (onFirstFetch) {
    const bin = join(out, "bin");
    mkdirSync(bin);
    writeFileSync(
      join(bin, "git"),
      `#!/bin/sh\ncase " $* " in *" --progress "*) ${onFirstFetch} ;; esac\nexec '${git}' "$@"\n`,
    );
    chmodSync(join(bin, "git"), 0o755);
    env.PATH = `${bin}${delimiter}${env.PATH}`;
  }
  const run = spawnSync("bash", [script, `file://${join(root, "forge")}`, out], { env, encoding: "utf8" });
  const result = join(out, "result.md");
  return { ...run, result: existsSync(result) ? readFileSync(result, "utf8") : null };
}

/** How long the table says a phase took, in seconds. */
function took(result, phase) {
  const row = result.match(new RegExp(`^\\| ${phase} \\| ([0-9.]+) s`, "m"));
  assert.ok(row, `no row for ${phase} in:\n${result}`);
  return Number(row[1]);
}

test("the first fetch is the one measured: what it kept, and its receiving phase", () => {
  const run = measure("whole");
  assert.equal(run.status, 0, run.stderr);
  const kept = run.result.match(/kept on disk: ([0-9.]+) MiB/);
  assert.ok(Number(kept[1]) > 1, run.result);
  took(run.result, "receiving the pack");
});

test("a fetch that fails fails the run and says what git said", () => {
  const run = measure("refused", "echo 'error: refused here' >&2; exit 129");
  assert.notEqual(run.status, 0);
  assert.match(run.stderr, /exited 129/);
  assert.match(run.stderr, /refused here/);
  assert.equal(run.result, null);
});

test("a fetch that succeeds and brings nothing fails the run", () => {
  const run = measure("empty", "exit 0");
  assert.notEqual(run.status, 0);
  assert.match(run.stderr, /nothing to measure/);
  assert.equal(run.result, null);
});

test("a progress line is timed when git says it, not when the fetch ends", () => {
  const run = measure("timed", "echo 'remote: Enumerating objects: 1' >&2; sleep 2");
  assert.equal(run.status, 0, run.stderr);
  assert.ok(took(run.result, "connecting and negotiating") < 1.5, run.result);
  assert.ok(took(run.result, "the server counting and compressing") > 1.5, run.result);
});
