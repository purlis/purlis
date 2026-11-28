// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **The steps a Mac build shares, written once** (#8012 item 2): a self-hosted runner's own Cargo,
// rustup and temporary folder (`.github/actions/job-home`), the check that a self-hosted Mac's
// window can be painted (`.github/actions/mac-paint-check`), and sccache with writes on main alone
// (`.github/actions/sccache`). Each was copied into release.yml, outcome-bars.yml and
// budget-run.yml (sccache into ci.yml's scenario steps too), so a fix such as #7943's sccache
// `MODE` had to land three times. Run with `node --test tools/`.
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { test } from "node:test";

import { jobLines } from "./workflow-jobs.mjs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const workflows = readdirSync(new URL("../.github/workflows/", import.meta.url)).filter((f) => f.endsWith(".yml"));
const code = (text) =>
  text
    .split("\n")
    .filter((l) => !l.trim().startsWith("#"))
    .join("\n");

/** What only each action's own copy may hold, and the jobs that use it. */
const ACTIONS = {
  "job-home": {
    marks: [/mkdir -p "\$home\/crate_home\/bin"/, /echo "CARGO_HOME=\$home\/crate_home"/],
    users: ["budget-run.yml budget-run", "outcome-bars.yml outcome-bars", "release.yml build"],
  },
  "mac-paint-check": {
    marks: [/IOConsoleUsers/, /CGSSessionScreenIsLocked/],
    users: ["budget-run.yml budget-run", "outcome-bars.yml outcome-bars"],
  },
  sccache: {
    marks: [/mozilla-actions\/sccache-action@/, /SCCACHE_GHA_RW_MODE="\$MODE"/],
    users: ["budget-run.yml budget-run", "ci.yml scenario", "outcome-bars.yml outcome-bars"],
  },
};

for (const [name, { marks, users }] of Object.entries(ACTIONS)) {
  test(`${name}'s steps are written in .github/actions/${name} alone, and every job that ran them uses it`, () => {
    const action = code(read(`.github/actions/${name}/action.yml`));
    assert.match(action, /^ {2}using: composite$/m);
    for (const mark of marks) assert.match(action, mark, `the action holds ${mark}`);
    const using = [];
    for (const file of workflows) {
      const text = read(`.github/workflows/${file}`);
      for (const mark of marks) assert.doesNotMatch(code(text), mark, `${file} still has its own copy (${mark})`);
      for (const [job, lines] of jobLines(text)) {
        if (lines.some((l) => l.trim() === `uses: ./.github/actions/${name}`)) using.push(`${file} ${job}`);
      }
    }
    assert.deepEqual(using.sort(), users);
  });
}

test("a self-hosted runner's own steps are used only where the runner is self-hosted", () => {
  for (const file of ["budget-run.yml", "outcome-bars.yml", "release.yml"]) {
    const steps = code(read(`.github/workflows/${file}`)).split(/\n(?= {6}- )/);
    for (const name of ["job-home", "mac-paint-check"]) {
      for (const step of steps.filter((s) => s.includes(`uses: ./.github/actions/${name}\n`) || s.endsWith(`uses: ./.github/actions/${name}`))) {
        assert.match(step, /^ {8}if: runner\.environment == 'self-hosted'$/m, `${file}: ${name} on a hosted runner`);
      }
    }
  }
});

test("the paint check names the runbook section of the job that runs it", () => {
  const section = (file) => {
    const step = code(read(`.github/workflows/${file}`))
      .split(/\n(?= {6}- )/)
      .find((s) => s.includes("uses: ./.github/actions/mac-paint-check"));
    return /^ {10}runbook: (.*)$/m.exec(step)?.[1];
  };
  assert.equal(section("budget-run.yml"), "The budget run on the benchmark Mac");
  assert.equal(section("outcome-bars.yml"), "The outcome bars on a self-hosted Mac");
  const updating = read("docs/updating.md");
  for (const file of ["budget-run.yml", "outcome-bars.yml"]) assert.match(updating, new RegExp(`^#+ ${section(file)}$`, "m"));
});

test("sccache says whether it arrived, for the notice of its hits", () => {
  const action = read(".github/actions/sccache/action.yml");
  assert.match(action, /^ {2}arrived:\n {4}description: .*\n {4}value: \$\{\{ steps\.sccache\.outcome \}\}$/m);
  for (const file of ["ci.yml", "outcome-bars.yml"]) {
    const text = code(read(`.github/workflows/${file}`));
    assert.doesNotMatch(text, /steps\.sccache\.outcome/, file);
    assert.match(text, /if: runner\.os == 'macOS' && !cancelled\(\) && steps\.sccache\.outputs\.arrived == 'success'/, file);
  }
});
