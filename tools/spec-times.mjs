// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **What each macOS scenario spec takes, for `app/e2e/spec-times.json`** (#8823), which
// `app/e2e/parts.ts` weighs the four macOS parts by.
//
//   node tools/spec-times.mjs [--runs <n>] [--repo <owner>/<repo>]
//
// Reads the job logs of the `scenario tests (macos-latest, part k of 4)` jobs of the newest <n>
// (default 8) `ci.yml` merge group runs whose four parts all passed, through `gh`, and writes each
// spec's median time over them into `app/e2e/spec-times.json`. A push to `main` runs no part since
// #9069, and a merge group's run most often ends `cancelled` once its group merges (`stale-group`),
// after the parts, which the queue gates on, have passed: so it is the parts, not the run, that
// must be green. Run it when the parts' notices
// (`Slowest scenario spec files`) or the jobs' own times show the parts drifting apart, read the
// diff, and commit the file: the cut then follows. No CI job writes it, so a part changes only
// in a reviewed commit.
//
// A spec's time is from its `RUNNING` line to the next spec's, so the session WebdriverIO starts
// and ends between them (the app's window drawn again, the plane emptied) is charged to the spec
// it serves. The last spec of a part has no next start: its own end, plus the median of the
// other gaps. A spec retried after a failure is charged every run.
//
// It needs `gh`, signed in. The repository is purlis/purlis unless `--repo` names another.
import { spawnSync } from "node:child_process";
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

/** Where `parts.ts` reads the times. */
export const SPEC_TIMES = join(
  dirname(fileURLToPath(import.meta.url)),
  "..",
  "app",
  "e2e",
  "spec-times.json",
);

const MARK =
  /^(\S+Z) \[\d+-\d+\] (RUNNING|PASSED|FAILED) in .* - \S*\/e2e\/specs\/(\S+\.e2e\.ts)\s*$/;

const median = (values) => {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = Math.floor(sorted.length / 2);
  return sorted.length % 2
    ? sorted[middle]
    : (sorted[middle - 1] + sorted[middle]) / 2;
};

/** Each spec's seconds in one part's job log, by the RUNNING, PASSED and FAILED lines of its run. */
export function secondsOfLog(text) {
  const marks = [];
  for (const line of text.split("\n")) {
    const found = MARK.exec(line.trimEnd());
    if (found)
      marks.push({
        at: Date.parse(found[1]) / 1000,
        verb: found[2],
        spec: found[3],
      });
  }
  const starts = marks.filter((mark) => mark.verb === "RUNNING");
  const ends = marks.filter((mark) => mark.verb !== "RUNNING");
  /** The end of the run started at `start`: the first PASSED or FAILED of its spec after it. */
  const endOf = (start) =>
    ends.find((end) => end.spec === start.spec && end.at >= start.at);
  const gaps = [];
  for (let i = 0; i + 1 < starts.length; i += 1) {
    const end = endOf(starts[i]);
    if (end) gaps.push(starts[i + 1].at - end.at);
  }
  const gap = gaps.length ? median(gaps) : 0;
  const times = {};
  starts.forEach((start, i) => {
    const next = starts[i + 1];
    const end = endOf(start);
    const seconds = next
      ? next.at - start.at
      : end
        ? end.at - start.at + gap
        : 0;
    times[start.spec] =
      Math.round(((times[start.spec] ?? 0) + seconds) * 10) / 10;
  });
  return times;
}

/** Each spec's median over the runs it ran in, to the nearest second, keyed in name order. */
export function medianTimes(runs) {
  const seen = {};
  for (const run of runs)
    for (const [spec, seconds] of Object.entries(run))
      (seen[spec] ??= []).push(seconds);
  return Object.fromEntries(
    Object.keys(seen)
      .sort()
      .map((spec) => [spec, Math.round(median(seen[spec]))]),
  );
}

function ghCli(args) {
  const done = spawnSync("gh", args, {
    encoding: "utf8",
    maxBuffer: 256 * 1024 * 1024,
  });
  if (done.status !== 0)
    throw new Error(`gh ${args.join(" ")}: ${done.stderr.trim()}`);
  return done.stdout;
}

const PART = /^scenario tests \(macos-latest, part \d+ of 4\)$/;

export function pull({ repo, runs, gh = ghCli }) {
  const ids = JSON.parse(
    gh([
      "run",
      "list",
      "-R",
      repo,
      "-w",
      "ci.yml",
      "-e",
      "merge_group",
      "-L",
      String(runs * 6),
      "--json",
      "databaseId",
    ]),
  ).map((run) => run.databaseId);
  const measured = [];
  for (const id of ids) {
    if (measured.length === runs) break;
    const jobs = gh([
      "api",
      "--paginate",
      `repos/${repo}/actions/runs/${id}/jobs?per_page=100`,
      "--jq",
      '.jobs[] | select(.conclusion == "success") | [.id, .name] | @tsv',
    ])
      .split("\n")
      .map((row) => row.split("\t"))
      .filter(([, name]) => PART.test(name ?? ""));
    // A run cut short, or failed, before its four parts passed measures nothing.
    if (jobs.length !== 4) continue;
    const times = {};
    for (const [job] of jobs)
      Object.assign(
        times,
        secondsOfLog(gh(["api", `repos/${repo}/actions/jobs/${job}/logs`])),
      );
    console.error(`run ${id}: ${Object.keys(times).length} specs`);
    measured.push(times);
  }
  if (measured.length === 0)
    throw new Error("no merge group run passed the four macOS parts");
  return { measured: measured.length, times: medianTimes(measured) };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const flag = (name, fallback) => {
    const at = process.argv.indexOf(name);
    return at >= 0 ? process.argv[at + 1] : fallback;
  };
  const { measured, times } = pull({
    repo: flag("--repo", "purlis/purlis"),
    runs: Number(flag("--runs", "8")),
  });
  writeFileSync(SPEC_TIMES, `${JSON.stringify(times, null, 2)}\n`);
  console.error(
    `${Object.keys(times).length} specs, the median of ${measured} runs: ${SPEC_TIMES}`,
  );
}
