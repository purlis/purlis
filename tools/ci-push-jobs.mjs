#!/usr/bin/env node
// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **Every job that runs on a push to main has chosen what its red means (#4471).** `ci` on main
// ending `failure` does two things: `release.yml` publishes no dev build, and `tools/land.mjs`
// refuses to land. Both read the run's conclusion, and any job can turn that red, required or
// not: `outcome bars`, which no check required, stopped both on 2026-11-01. So each job of
// `ci.yml` that can run on a push is one of:
//
// - **required**: a required check names it, or a job that is reached reads its result. A job a
//   required job only `needs` is not reached: with `!cancelled()` that job runs and passes
//   whatever the need did, and with no `if:` it is skipped, and a skipped check counts as passing.
//   Only `needs.<job>.result` (or `needs.*.result`) reads the answer.
// - **evidence**: `continue-on-error` is true on a push, so its red reaches neither the queue nor
//   the run (V70, ADR 0086 as amended 2026-10-04).
// - **listed**: in `LISTED`, with the reason it may stop landing while no check requires it.
//
// `ci-push-jobs.test.mjs` runs this on `ci.yml`, in the tools' tests of `web`'s part 2, which
// `web (types, lint, format, test)` reads, so a job that has not chosen fails a pull request.
// `node tools/ci-push-jobs.mjs [workflow]` prints every job's standing.
//
// `node tools/ci-push-jobs.mjs queue-verdict [sha]` is the push run's `queue-verdict` job (#9069):
// it reads, through `gh`, every `ci.yml` merge group run of `sha` (default `GITHUB_SHA`) in
// `GITHUB_REPOSITORY`, and exits 1 with one `::error` line unless each check `queueChecks` names
// (those the queue gates on, `QUEUE_GATES`, that the push does not run) passed in one of them. A
// read GitHub does not answer is tried again for about three minutes. It only reads, so a person
// can run it by hand with `GITHUB_REPOSITORY=purlis/purlis` to see why a push run on main is red.
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import process from "node:process";
import { fileURLToPath } from "node:url";

/**
 * The checks main requires that `ci.yml` posts, as branch protection names them. The list is held
 * here because a pull request's run cannot be made to depend on a read of protection: `ci-health`
 * compares it with main's rules each week and says when they part.
 */
export const REQUIRED_CHECKS = [
  "app builds (macos-latest)",
  "app builds (ubuntu-24.04)",
  // Required since #5277: the outcome bars' Linux leg, carried by `outcome-bars-linux-checks`. It
  // passed all 14 of main's runs that finished it from #5379's merge to 2026-11-06, by the person's
  // ruling of 2026-11-05 that Linux becomes required once #5277 is fixed. macOS's leg is not
  // required yet (#2786).
  "outcome bars (ubuntu-24.04)",
  // Required since #4335 (2026-11-02): it passed 60 of 60 merge-queue runs and 40 of 40 pushes on
  // 2026-11-01 and 11-02, and always ended before the slowest other job, so it costs no wait.
  "parity against a Docker pool (host, protocol, sandbox, browsers)",
  // Required since #7188 (the ruling of 2026-11-18): remote is trusted only if a live chat survives
  // what the link does, so a pull request that touches remote code waits on this job's fault
  // suite, and its red on a push is main's. It was evidence (`continue-on-error` on a push) until
  // then. The operator adds it to branch protection; `ci-health` says until they do.
  "parity against Docker on another machine, over SSH and TLS",
  "recorded behaviour",
  "rust (fmt, clippy, test)",
  "rust (licences, advisories)",
  "scenario tests (macos-latest)",
  "scenario tests (ubuntu-24.04)",
  // Required since #5176, by the person's ruling of 2026-11-07: Pool setup's run on Docker, carried
  // by `pool-setup-scenario-checks`. It passed 12 of 12 of main's completed runs before.
  "scenario tests (ubuntu-24.04, Pool setup on Docker)",
  "web (types, lint, format, test)",
];

/** The checks main requires that another workflow posts: they say nothing of `ci.yml`. */
export const REQUIRED_ELSEWHERE = ["docs (build, links, reachable)"];

/**
 * **The checks the merge queue gates on: main's ruleset's required status checks (#9069).** The
 * queue merges a group as soon as these pass, and `stale-group` then cancels whatever of the
 * group's run is still going, so only these are sure to have ended in that run. They are fewer
 * than `REQUIRED_CHECKS`, which also holds what `ci.yml`'s own gates read: on 2026-12-05 the
 * ruleset named these ten, and neither parity check nor `outcome bars (ubuntu-24.04)` (research of
 * #9069, §3). So a check outside this list may read `cancelled` in a group that merged green, and
 * `queue-verdict` never asks for one: every required check a push skips must be in here, and the
 * push runs the rest itself (`ci-push-jobs.test.mjs`). When the ruleset gains or loses a check,
 * this list moves with it.
 */
export const QUEUE_GATES = [
  "app builds (macos-latest)",
  "app builds (ubuntu-24.04)",
  "docs (build, links, reachable)",
  "recorded behaviour",
  "rust (fmt, clippy, test)",
  "rust (licences, advisories)",
  "scenario tests (macos-latest)",
  "scenario tests (ubuntu-24.04)",
  "scenario tests (ubuntu-24.04, Pool setup on Docker)",
  "web (types, lint, format, test)",
];

/** Jobs that may stop landing and releases with no required check behind them, and why. */
export const LISTED = {
  changes:
    "A fault here is a fault in the scope tool: every scope then runs, so nothing goes unchecked, and on a push every scope runs anyway. It stays red on main for a person to fix the tool.",
  "queue-verdict":
    "Its red is the point: a push skips the suites the merge queue ran (#9069), so this job carries their verdict into the push's run, which release.yml and land.mjs read. Red means the queue did not pass this commit, or it reached main without the queue.",
};

/**
 * **The jobs that run on a push to main, each with why (#9069, ADR 0127 as amended 2026-12-05).**
 * The push is the commit the merge queue just ran: the queue merges by fast-forward, so its group's
 * run and the push's run are of one SHA. Every other job carries `github.event_name != 'push' &&`
 * in its `if:`, and `ci-push-jobs.test.mjs` fails when the jobs that can run on a push and this
 * list part, so a new job starts out skipped on a push and one taken off a push leaves the list.
 */
export const ON_PUSH = {
  changes: "every job reads its scopes, and on a push every scope is on: the jobs below need it to start",
  "queue-verdict":
    "reads the merge group's run of this commit, so this run is green only if the checks it no longer runs passed there",
  "rust-build":
    "saves the `rust` Rust cache on main, which every pull request's and merge group's Rust test parts restore",
  "rust-build-app":
    "saves the `rust-app` Rust cache on main, which every pull request's and merge group's app test parts restore",
  "rust-build-app-e2e":
    "saves the `rust-app-e2e` Rust cache on main, which every pull request's and merge group's e2e test parts restore",
  lint: "saves fmt and clippy's Rust cache on main, which every pull request's and merge group's `lint` restores",
  app: "saves each OS's app build cache (and the npm and apt caches) on main, which every app build restores",
  deny: "saves cargo-deny's tarball on main when its version moves, and reads today's advisories, in about a minute",
  bench: "saves the bench cache on main and measures the commit that `bench-record` writes down (evidence on a push)",
  "bench-record": "writes main's latency point for this commit (evidence): only a push to main records one",
  parity:
    "saves parity's Rust cache on main, and the queue does not always finish it: `stale-group` cancels a merged group's run",
  "remote-parity-build":
    "remote parity's build: the queue's run of remote parity is cancelled with its group once it merges (117 of 285)",
  "remote-parity-routes": "a part of remote parity, which this push run is the only whole run of (see `remote-parity-build`)",
  "remote-parity-faults": "a part of remote parity, which this push run is the only whole run of (see `remote-parity-build`)",
  "remote-parity": "carries remote parity's check, which this push run is the only whole run of (see `remote-parity-build`)",
  "outcome-bars-linux":
    "the queue does not gate on its check, so `stale-group` may cancel it once the group merges: the push runs it to the end, and saves its cache on main",
  "outcome-bars-linux-checks":
    "carries `outcome bars (ubuntu-24.04)`, required but not gated by the queue (`QUEUE_GATES`), so only this push run is sure to end it",
};

/**
 * **Jobs whose steps save a Rust cache on main, but that do not run on the push, and why the
 * nightly's save is enough.** The nightly run is on `refs/heads/main`, so it saves every cache
 * main saves, once a day: a pull request or merge group restores a cache at most a day old. A
 * dependency cache moves only when `Cargo.lock` or the toolchain does, so a day costs those
 * builds the crates that moved, where saving on every push re-ran the whole suite to save it.
 */
export const NIGHTLY_CACHES = {
  scenario:
    "macOS's scenario legs run only in the queue, which restores main's cache and sccache: a day-old one costs them the moved crates, where saving it on each push cost about 170 macOS minutes",
  "scenario-linux":
    "Linux's scenario parts (and Pool setup and stress.yml, which restore this cache) take a day-old dependency cache, where saving it on each push cost about 60 runner minutes",
  "pool-setup-scenario":
    "saves nothing: it shares the scenario steps but restores `scenario-linux`'s cache with `save-if` false for its matrix (#5858)",
  "app-evidence":
    "saves nothing: it shares the app steps, whose rust-cache step is skipped for the evidence-only images; it runs nightly alone",
  windows: "an evidence job of the nightly alone, which saves its own cache there as it always did (V70)",
};

const WORDS = /'(?:[^']|'')*'|&&|\|\||==|!=|[!(),]|[\w.*\-[\]]+/g;
const UNKNOWN = undefined;

/** What a push to main knows. Anything else (`needs.*`, `matrix.*`) depends on the run. */
const PUSH = { "github.event_name": "push", "github.ref": "refs/heads/main" };
const CALLS = { cancelled: false, always: true };

const truth = (value) => (value === UNKNOWN ? UNKNOWN : Boolean(value));

/**
 * A GitHub expression read as a push to main reads it: true, false, or `undefined` for what only
 * the run can know. An unknown stays unknown through `!`, and through `&&` and `||` unless the
 * other side settles it, so only a known false can take a job off a push. What this cannot parse
 * is unknown too.
 */
export function evaluate(source, facts = PUSH) {
  const inner = /^\s*\$\{\{(.*)\}\}\s*$/s.exec(source);
  const words = (inner ? inner[1] : source).match(WORDS) ?? [];
  let at = 0;
  const atom = () => {
    const word = words[at++];
    if (word === undefined) throw new Error("the expression ended early");
    if (word === "(") {
      const value = or();
      if (words[at++] !== ")") throw new Error("a bracket did not close");
      return value;
    }
    if (word === "!") {
      const value = truth(atom());
      return value === UNKNOWN ? UNKNOWN : !value;
    }
    if (word.startsWith("'")) return word.slice(1, -1).replaceAll("''", "'");
    if (word === "true") return true;
    if (word === "false") return false;
    if (words[at] === "(") {
      at += 1;
      while (words[at] !== ")") {
        if (words[at] === ",") at += 1;
        else or();
      }
      at += 1;
      return word in CALLS ? CALLS[word] : UNKNOWN;
    }
    return facts[word];
  };
  const compare = () => {
    const left = atom();
    if (words[at] !== "==" && words[at] !== "!=") return left;
    const equal = words[at++] === "==";
    const right = atom();
    if (left === UNKNOWN || right === UNKNOWN) return UNKNOWN;
    return (left === right) === equal;
  };
  const and = () => {
    let value = compare();
    while (words[at] === "&&") {
      at += 1;
      const right = compare();
      if (truth(value) === false) continue;
      value = truth(right) === false ? false : value === UNKNOWN ? UNKNOWN : right;
    }
    return value;
  };
  const or = () => {
    let value = and();
    while (words[at] === "||") {
      at += 1;
      const right = and();
      if (truth(value) === true) continue;
      value = truth(right) === true ? right : value === UNKNOWN ? UNKNOWN : right;
    }
    return value;
  };
  try {
    const value = or();
    return at === words.length ? truth(value) : UNKNOWN;
  } catch {
    return UNKNOWN;
  }
}

/**
 * The checks the push leaves to the merge group's run: those the queue gates on (`QUEUE_GATES`)
 * that `ci.yml` posts and no job in `text` posts on a push. What the push runs itself, it answers
 * for in its own run; what the queue does not gate on, its group's run cannot vouch for.
 */
export function queueChecks(text) {
  const jobs = jobsOf(text);
  const pushed = jobs.filter(onPush);
  return QUEUE_GATES.filter(
    (check) =>
      jobs.some((job) => nameMatches(job.name, check)) && !pushed.some((job) => nameMatches(job.name, check)),
  );
}

/**
 * Whether the merge group runs of a commit passed every check in `want`: `runs` holds each run's
 * jobs (`{ name, conclusion }`), every attempt's. A check passed when any of them passed it, as a
 * re-run that went green lets the queue merge. No run at all is not green: the commit reached main
 * without the queue, so nothing ran the suites this push skips.
 */
export function queueVerdict(runs, want) {
  if (runs.length === 0) return { green: false, why: "no merge group ran this commit" };
  const jobs = runs.flat();
  const red = want
    .filter((check) => !jobs.some((job) => job.name === check && job.conclusion === "success"))
    .map((check) => {
      const seen = jobs.filter((job) => job.name === check).map((job) => job.conclusion ?? job.status);
      return `${check} (${seen.length > 0 ? seen.join(", ") : "never ran"})`;
    });
  return red.length === 0 ? { green: true, why: "" } : { green: false, why: `not green in the merge queue: ${red.join("; ")}` };
}

/** What a pull request's run and a merge group's run know (`ci-stages.mjs`, #7335). */
export const PULL_REQUEST = { "github.event_name": "pull_request" };
export const MERGE_GROUP = { "github.event_name": "merge_group" };

/** Whether a job can run on a push: only an `if:` known to be false says it cannot. */
export const onPush = (job) => job.if === undefined || evaluate(job.if) !== false;

const scalar = (value) => value.trim().replace(/^(["'])(.*)\1$/, "$2");

/** A key's value on its own line, or the block scalar or list under it at `lines[at + 1]`. */
function valueAt(lines, at, value) {
  const rest = value.trim();
  if (rest !== "" && !/^[|>][-+]?$/.test(rest)) return rest;
  const under = [];
  for (let i = at + 1; i < lines.length && /^ {6}/.test(lines[i]); i += 1) under.push(lines[i].trim());
  return rest === "" ? under : under.join(" ");
}

function needsOf(value) {
  if (value === undefined) return [];
  if (Array.isArray(value)) return value.map((item) => item.replace(/^- /, "").trim());
  return value.replace(/^\[|\]$/g, "").split(",").map((item) => item.trim()).filter(Boolean);
}

/**
 * The jobs of a workflow's text: `{ id, name, needs, if, continueOnError, reads, text }`, where
 * `reads` is the jobs whose result it reads. Line by line, as the other tools read workflows: the
 * tools' tests have no packages to load. A workflow written so that no job can be read is an
 * error rather than a pass.
 */
export function jobsOf(text) {
  const lines = text.split("\n");
  const start = lines.indexOf("jobs:");
  if (start < 0) throw new Error("no jobs: this workflow has no `jobs:` to read");
  const jobs = [];
  let job;
  const body = [];
  const close = () => {
    if (!job) return;
    const code = body.filter((line) => !/^\s*#/.test(line));
    const key = (name) => {
      const at = code.findIndex((line) => line.startsWith(`    ${name}:`));
      return at < 0 ? undefined : valueAt(code, at, code[at].slice(`    ${name}:`.length));
    };
    const source = code.join("\n");
    jobs.push({
      ...job,
      name: scalar(key("name") ?? job.id),
      needs: needsOf(key("needs")),
      if: key("if"),
      continueOnError: key("continue-on-error"),
      reads: needsOf(key("needs")).filter(
        (need) => source.includes(`needs.${need}.result`) || source.includes("needs.*.result"),
      ),
      text: source,
    });
    body.length = 0;
  };
  for (const line of lines.slice(start + 1)) {
    if (/^\S/.test(line)) break;
    const id = /^ {2}([\w-]+):\s*$/.exec(line);
    if (id) {
      close();
      job = { id: id[1] };
    } else if (job) body.push(line);
  }
  close();
  if (jobs.length === 0) throw new Error("no jobs: nothing under `jobs:` could be read");
  return jobs;
}

/** Whether a job's name posts `check`: `${{ }}` in the name stands for whatever the matrix writes. */
export const nameMatches = (name, check) =>
  new RegExp(
    `^${name
      .split(/\$\{\{.*?\}\}/)
      .map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"))
      .join(".*")}$`,
  ).test(check);

const REFUSED = (job) =>
  `Job "${job.id}" runs on a push to main and nothing requires it. When it fails, ci on main ` +
  "ends in failure: tools/land.mjs stops all landing and release.yml publishes no dev build. " +
  "Choose one: make it required (a job a required check reaches reads needs." +
  `${job.id}.result; only needing it is not enough), make it evidence (continue-on-error: true), ` +
  "or add it to LISTED in tools/ci-push-jobs.mjs with the reason it may stop landing (#4471).";

/**
 * Every job of `text` by its standing on a push: `required`, `reached`, `evidence`, `listed`,
 * `absent` (it never runs on one), and `refused`, each refused one with its `why`. `listed` is
 * `{ job id: reason }`, and a listing that has no reason or does nothing is refused too.
 */
export function sortJobs(text, { required, listed }) {
  const jobs = jobsOf(text);
  const byId = new Map(jobs.map((job) => [job.id, job]));
  const named = jobs.filter((job) => required.some((check) => nameMatches(job.name, check)));
  const seen = new Set(named.map((job) => job.id));
  for (const id of seen) for (const need of byId.get(id).reads) seen.add(need);

  const out = { required: [], reached: [], evidence: [], listed: [], absent: [], refused: [] };
  for (const job of jobs) {
    const reason = listed[job.id];
    const isListed = reason !== undefined;
    const evidence = job.continueOnError !== undefined && evaluate(job.continueOnError) === true;
    const fine = named.includes(job) || seen.has(job.id) || evidence;
    if (!onPush(job)) {
      if (isListed) out.refused.push({ ...job, why: `Job "${job.id}" is in LISTED but never runs on a push: take it off.` });
      else out.absent.push(job);
    } else if (fine && isListed) {
      out.refused.push({ ...job, why: `Job "${job.id}" is in LISTED but is required or evidence now: take it off.` });
    } else if (named.includes(job)) out.required.push(job);
    else if (seen.has(job.id)) out.reached.push(job);
    else if (evidence) out.evidence.push(job);
    else if (isListed && reason.trim() !== "") out.listed.push({ ...job, reason });
    else out.refused.push({ ...job, why: REFUSED(job) });
  }
  for (const id of Object.keys(listed)) {
    if (!byId.has(id)) out.refused.push({ id, why: `"${id}" is in LISTED but ci.yml has no such job: take it off.` });
  }
  for (const check of required) {
    if (!jobs.some((job) => nameMatches(job.name, check))) {
      out.refused.push({ id: check, why: `The required check "${check}" has no job to post it, so nothing gates it: name a job for it, or take it off REQUIRED_CHECKS and branch protection.` });
    }
  }
  return out;
}

/**
 * What `live` (the checks main requires now, from `requiredNames` in `land.mjs`) and this file's
 * lists disagree on: `{ missing, extra }`. `missing` is required on main and unknown here.
 */
export function requiredDrift(live) {
  const known = [...REQUIRED_CHECKS, ...REQUIRED_ELSEWHERE];
  return {
    missing: live.filter((check) => !known.includes(check)),
    extra: known.filter((check) => !live.includes(check)),
  };
}

/**
 * How long `queue-verdict` waits before each new try of a read GitHub did not answer: about three
 * minutes in all, longer than a secondary rate limit or a short outage usually lasts. Each wait is
 * longer than the one before it.
 */
export const RETRY_SECONDS = [10, 20, 30, 40, 50, 60];

/** `gh` with JSON out, once: its error carries what `gh` said on stderr. */
function ghOnce(args) {
  try {
    return JSON.parse(execFileSync("gh", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }));
  } catch (error) {
    const said = String(error.stderr ?? "").trim().split("\n").at(-1);
    throw new Error(said || error.message);
  }
}

const sleepSeconds = (seconds) => execFileSync("sleep", [String(seconds)]);

/** `call()`, tried again after each wait in `RETRY_SECONDS`: an API error is not an answer. */
function retried(call, sleep) {
  for (let attempt = 0; ; attempt += 1) {
    try {
      return call();
    } catch (error) {
      if (attempt === RETRY_SECONDS.length) {
        const waited = RETRY_SECONDS.reduce((a, b) => a + b, 0);
        throw new Error(`${attempt + 1} tries over ${waited} s: ${error.message}`);
      }
      sleep(RETRY_SECONDS[attempt]);
    }
  }
}

const ERROR = "::error title=queue verdict::";

/**
 * `queue-verdict [sha]`: the push run's job of the same name. It reads every merge group run of
 * the commit and returns 1, with one `::error` line, unless each check in `want` passed in one of
 * them. `gh` runs one `gh` command and returns its JSON; `sleep` waits so many seconds.
 */
export function queueVerdictMain({ sha, repo, want, gh = ghOnce, sleep = sleepSeconds, log = console.log }) {
  let runs;
  try {
    const read = (args) => retried(() => gh(args), sleep);
    const { workflow_runs: listed } = read(["api", `repos/${repo}/actions/workflows/ci.yml/runs?event=merge_group&head_sha=${sha}&per_page=100`]);
    runs = listed.map((run) =>
      read(["api", "--paginate", "--slurp", `repos/${repo}/actions/runs/${run.id}/jobs?filter=all&per_page=100`]).flatMap((page) => page.jobs),
    );
  } catch (error) {
    log(
      `${ERROR}Could not read ${sha}'s merge group runs from GitHub's API, after ${error.message}. ` +
        "Nothing is known to be wrong with the commit: re-run this job once the API answers, and this run goes green if the queue passed it.",
    );
    return 1;
  }
  if (runs.length === 0) {
    log(
      `${ERROR}${sha} reached main without the merge queue (a push past it, or a bypass), so nothing ran the checks this push leaves to it: ${want.join("; ")}. ` +
        "main stays red, and tools/land.mjs lands nothing, until a commit after it passes. To clear it, land a pull request through the queue labelled fixes-main " +
        "(the fix, if the commit needs one): its merge group runs every check on main as it then is, and its push run reads that.",
    );
    return 1;
  }
  const { green, why } = queueVerdict(runs, want);
  if (green) {
    log(`The merge queue passed ${sha}'s ${want.length} checks this push does not run: ${want.join("; ")}.`);
    return 0;
  }
  log(`${ERROR}${sha}: ${why}. This push runs only what the queue does not (#9069), so its run is red; the nightly runs everything.`);
  return 1;
}

function main(argv) {
  const ci = fileURLToPath(new URL("../.github/workflows/ci.yml", import.meta.url));
  if (argv[0] === "queue-verdict") {
    const sha = argv[1] ?? process.env.GITHUB_SHA;
    const repo = process.env.GITHUB_REPOSITORY;
    if (!sha || !repo) {
      console.log(`${ERROR}queue-verdict needs a commit (its argument or GITHUB_SHA) and GITHUB_REPOSITORY.`);
      process.exitCode = 1;
      return;
    }
    process.exitCode = queueVerdictMain({ sha, repo, want: queueChecks(readFileSync(ci, "utf8")) });
    return;
  }
  const path = argv[0] ?? ci;
  const sorted = sortJobs(readFileSync(path, "utf8"), { required: REQUIRED_CHECKS, listed: LISTED });
  for (const standing of ["required", "reached", "evidence", "listed", "absent"]) {
    for (const job of sorted[standing]) console.log(`${standing}  ${job.id}${job.reason ? `: ${job.reason}` : ""}`);
  }
  for (const job of sorted.refused) console.error(job.why);
  process.exitCode = sorted.refused.length > 0 ? 1 : 0;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main(process.argv.slice(2));
