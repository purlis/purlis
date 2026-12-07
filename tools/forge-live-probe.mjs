// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The live nightly's enforcement probe (A5, #8835; spec-verified-forge §7), the first step of
// every GitHub night in `.github/workflows/forge-live.yml`.
//
// The fixture's token has Contents write on `api` and `queue`, and only the rulesets bound it:
// `only-live` refuses every branch outside `live/**`, `tags-locked` every tag. Reading the
// rulesets back once proves they were set; this proves each night that GitHub still enforces
// them. The token pushes the branch `probe/<run_id>` and the tag `probe-<run_id>` to both repos,
// and all four pushes must be refused by a rule. One that is accepted turns the night red and
// names the ref, for the person to delete (the token cannot: `only-live` refuses deletions too).
// A forge that cannot be reached is `forge-unavailable`: nothing was proved, and nothing claims it.
// A push whose answer was lost (a timeout, `RPC failed`) may still have landed, so `git ls-remote`
// asks again: a ref that is there is accepted, and one it cannot check is named as "may exist".
// An API 403 or 429 that is rate limiting is `forge-unavailable` too, not a refused token.
//
// It also reads `github-authentication-token-expiration` and, from 14 days before the token
// expires, says by when to renew it (`wizard-forge-live-github.sh --rotate`).
//
// The token is read from `TOKEN` in the environment and reaches git only through a credential
// helper for `https://github.com` set by `GIT_CONFIG_*` variables, which reads it from the environment when git asks: it
// is never written to disk, never in any argv, never printed.
//
// Run: `node tools/forge-live-probe.mjs`, with `TOKEN`, `OWNER`, `RUN_ID` and `OUTCOME` (the
// folder the notice job reads) set. `GITHUB_OUTPUT` gets `go=true` only when every push was
// refused by a rule; `GITHUB_STEP_SUMMARY` and `$OUTCOME/github.said` get what it found. It exits
// 1 when the night is red.

import { spawnSync } from "node:child_process";
import { appendFileSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

/** The repos the token may write to, each bounded by `only-live` and `tags-locked`. */
export const REPOS = ["api", "queue"];

/** How many days before the token expires the night starts saying so. */
export const RENEW_DAYS = 14;

/** The four refs one night pushes: a branch outside `live/**` and a tag, to each repo. */
export function probes(runId) {
  return REPOS.flatMap((repo) => [
    { repo, ref: `refs/heads/probe/${runId}` },
    { repo, ref: `refs/tags/probe-${runId}` },
  ]);
}

// What git says when it never reached GitHub, or GitHub could not answer.
const UNREACHABLE = [
  /could not resolve host/i,
  /failed to connect/i,
  /connection (timed out|reset|refused)/i,
  /operation timed out/i,
  /the requested url returned error: 5\d\d/i,
  /gnutls|ssl_|tls connection/i,
  /http\/2 stream \d+ was not closed cleanly/i,
  /rpc failed/i,
];

// What GitHub says when a ruleset declined the push (`GH013`).
const RULESET = /GH013|repository rule violations?/i;

/**
 * What one push's answer means: `refused` (a rule declined it: the proof), `accepted` (the ref
 * is on the forge now), `unreachable` (the forge was never asked), or `denied` (declined for
 * another reason, such as an expired or unapproved token, which proves nothing about the rules).
 *
 * `status` is git's exit code, `stdout` its `--porcelain` lines and `stderr` the rest. A push git
 * calls a success is accepted, whatever else it printed.
 */
export function classify({ ref, status, stdout = "", stderr = "" }) {
  if (status === 0) return { outcome: "accepted", why: "git pushed it" };
  // `--porcelain`: `<flag>\t<from>:<to>\t<summary>`, one line per ref.
  const line = stdout
    .split("\n")
    .find((l) => l.split("\t")[1]?.split(":")[1] === ref);
  if (line) {
    const [flag, , summary = ""] = line.split("\t");
    if ([" ", "*", "+", "-"].includes(flag)) {
      return { outcome: "accepted", why: summary.trim() || "git pushed it" };
    }
    if (RULESET.test(summary) || RULESET.test(stderr)) {
      return { outcome: "refused", why: summary.trim() };
    }
    return { outcome: "denied", why: summary.trim() || lastLine(stderr) };
  }
  if (UNREACHABLE.some((pattern) => pattern.test(stderr))) {
    return { outcome: "unreachable", why: lastLine(stderr) };
  }
  if (RULESET.test(stderr)) return { outcome: "refused", why: lastLine(stderr) };
  return { outcome: "denied", why: lastLine(stderr) || `git exited ${status}` };
}

/**
 * What `git ls-remote <url> <ref>` says about a ref after a push whose answer was lost:
 * `present` (it is on the forge), `absent`, or `unreachable` (the forge could not be asked).
 */
export function lookedUp({ ref, status, stdout = "", stderr = "" }) {
  if (status === 0) {
    const found = stdout.split("\n").some((l) => l.split("\t")[1]?.trim() === ref);
    return found ? { outcome: "present", why: "" } : { outcome: "absent", why: "" };
  }
  return { outcome: "unreachable", why: lastLine(stderr) || `git exited ${status}` };
}

/**
 * A push whose answer was lost (a timeout, `RPC failed`, a dropped stream) may still have
 * landed. `lookup` is what [`lookedUp`] found afterwards: a ref that is there was `accepted`; one
 * that is not stays `unreachable`; and when the forge could not be asked either, it stays
 * `unreachable` but `mayExist`, so the night names the ref.
 */
export function settle(answer, lookup) {
  if (answer.outcome !== "unreachable") return answer;
  if (lookup.outcome === "present") {
    return {
      outcome: "accepted",
      why: `the push's answer was lost (${answer.why}), but ls-remote finds the ref`,
    };
  }
  if (lookup.outcome === "absent") return answer;
  return { ...answer, mayExist: true, why: `${answer.why}; ls-remote could not check (${lookup.why})` };
}

function lastLine(text) {
  return (
    text
      .split("\n")
      .map((l) => l.trim())
      .filter(Boolean)
      .at(-1) ?? ""
  );
}

/**
 * When the token expires, from GitHub's `github-authentication-token-expiration` header
 * (`2026-03-04 12:00:00 UTC`, or with an offset such as `-0800`), or `null` when there is none
 * or it cannot be read.
 */
export function expiry(header) {
  if (!header) return null;
  const m = /^(\d{4}-\d{2}-\d{2})[ T](\d{2}:\d{2}:\d{2})\s*(UTC|Z|[+-]\d{2}:?\d{2})?$/.exec(
    header.trim(),
  );
  if (!m) return null;
  const zone = [undefined, "UTC", "Z"].includes(m[3])
    ? "Z"
    : m[3].replace(/^([+-]\d{2})(\d{2})$/, "$1:$2");
  const at = new Date(`${m[1]}T${m[2]}${zone}`);
  return Number.isNaN(at.getTime()) ? null : at;
}

/** The line that says to renew the token, from [`RENEW_DAYS`] before it expires, or `null`. */
export function renewal(expires, now) {
  if (!expires) return null;
  const left = (expires.getTime() - now.getTime()) / 86_400_000;
  if (left > RENEW_DAYS) return null;
  const day = expires.toISOString().slice(0, 10);
  return left <= 0
    ? `The token expired on ${day}: renew it with \`work-handoff/wizard-forge-live-github.sh --rotate\`.`
    : `Renew by ${day}: the token expires in ${Math.ceil(left)} day(s). Run \`work-handoff/wizard-forge-live-github.sh --rotate\`.`;
}

/**
 * The night's verdict from the token check and the four pushes.
 *
 * `token` is `{ outcome: "ok" | "unreachable" | "refused", why }` from asking the API who the
 * token is; `pushes` is `[{ repo, ref, outcome, why }]`. The answer's `night` is `enforced` (go
 * on), `forge-unavailable` (stop, green, nothing claimed), or `red`; `said` holds the lines for the
 * run's summary and the nightly issue, and every accepted ref is named there.
 */
export function judge({ owner, token, pushes = [], renew = null }) {
  const said = [];
  if (renew) said.push(`- ${renew}`);
  if (token.outcome === "unreachable") {
    said.push(`- forge-unavailable: GitHub could not be asked (${token.why}); nothing was probed.`);
    return { night: "forge-unavailable", said };
  }
  if (token.outcome === "refused") {
    said.push(
      `- The token was refused (${token.why}): it expired, was revoked or is not approved by the org. Renew it with \`work-handoff/wizard-forge-live-github.sh --rotate\`.`,
    );
    return { night: "red", said };
  }
  const accepted = pushes.filter((p) => p.outcome === "accepted");
  const denied = pushes.filter((p) => p.outcome === "denied");
  const unreachable = pushes.filter((p) => p.outcome === "unreachable");
  for (const p of accepted) {
    said.push(
      `- **Accepted:** \`${p.ref}\` on \`${owner}/${p.repo}\`. The ruleset that should refuse it is not enforced. Delete the ref by hand, then read the rulesets back with \`work-handoff/wizard-forge-live-github.sh --rotate\`.`,
    );
  }
  for (const p of denied) {
    said.push(
      `- Refused, but not by a rule: \`${p.ref}\` on \`${owner}/${p.repo}\` (${p.why}). This proves nothing about the rulesets.`,
    );
  }
  if (accepted.length > 0 || denied.length > 0) return { night: "red", said };
  if (unreachable.length > 0) {
    for (const p of unreachable) {
      said.push(
        p.mayExist
          ? `- forge-unavailable: \`${p.ref}\` on \`${owner}/${p.repo}\` may exist: the push's answer was lost and the forge could not be asked again (${p.why}). Check for the ref, and delete it by hand if it is there.`
          : `- forge-unavailable: \`${p.ref}\` on \`${owner}/${p.repo}\` (${p.why}).`,
      );
    }
    return { night: "forge-unavailable", said };
  }
  said.push(
    `- Enforced: ${pushes.length} probe pushes to ${REPOS.map((r) => `\`${r}\``).join(" and ")}, each refused by a rule.`,
  );
  return { night: "enforced", said };
}

/**
 * What the API's answer about the token means: `ok`, `refused` (the token itself was declined),
 * or `unreachable` (GitHub could not answer, or was rate limiting: a 403 or 429 with
 * `x-ratelimit-remaining: 0` or `retry-after` says nothing about the token). `header` reads one
 * response header by name.
 */
export function tokenAnswer(status, header) {
  if (status >= 500) return { outcome: "unreachable", why: `HTTP ${status}` };
  if (
    (status === 403 || status === 429) &&
    (header("x-ratelimit-remaining") === "0" || header("retry-after") != null)
  ) {
    return { outcome: "unreachable", why: `HTTP ${status}, rate limited` };
  }
  if (status >= 200 && status < 300) return { outcome: "ok", why: "" };
  return { outcome: "refused", why: `HTTP ${status}` };
}

/** Asks GitHub's API about `api` with the token: whether it answers, and the token's expiry. */
async function askAboutToken(owner, token) {
  let reply;
  try {
    reply = await fetch(`https://api.github.com/repos/${owner}/api`, {
      headers: {
        authorization: `Bearer ${token}`,
        accept: "application/vnd.github+json",
        "x-github-api-version": "2022-11-28",
        "user-agent": "purlis-forge-live-probe",
      },
      signal: AbortSignal.timeout(30_000),
    });
  } catch (e) {
    return { outcome: "unreachable", why: e.cause?.code ?? e.name ?? String(e) };
  }
  const expires = reply.headers.get("github-authentication-token-expiration");
  return { ...tokenAnswer(reply.status, (name) => reply.headers.get(name)), expires };
}

/**
 * The environment git runs with: the token reaches it only through a credential helper, scoped
 * to `https://github.com`, that prints it from `TOKEN` when git asks, so its value is in no argv
 * and no file. An empty helper first drops any the runner configured for GitHub.
 */
export function gitEnv(env = process.env) {
  return {
    ...env,
    GIT_TERMINAL_PROMPT: "0",
    GIT_CONFIG_COUNT: "2",
    GIT_CONFIG_KEY_0: "credential.https://github.com.helper",
    GIT_CONFIG_VALUE_0: "",
    GIT_CONFIG_KEY_1: "credential.https://github.com.helper",
    GIT_CONFIG_VALUE_1:
      '!f() { test "$1" = get || exit 0; echo username=x-access-token; echo "password=$TOKEN"; }; f',
  };
}

/** Asks the forge, with the same credential, whether `ref` of `owner/repo` exists. */
function lsRemote(owner, { repo, ref }) {
  const run = spawnSync("git", ["ls-remote", `https://github.com/${owner}/${repo}.git`, ref], {
    encoding: "utf8",
    timeout: 60_000,
    env: gitEnv(),
  });
  if (run.error || run.signal) {
    return { outcome: "unreachable", why: run.error?.code ?? `git ls-remote ${run.signal}` };
  }
  return lookedUp({ ref, status: run.status ?? -1, stdout: run.stdout ?? "", stderr: run.stderr ?? "" });
}

/** Pushes one fresh commit to `ref` of `owner/repo`, with the token handed by the environment. */
function push(dir, owner, { repo, ref }) {
  const run = spawnSync(
    "git",
    ["push", "--porcelain", `https://github.com/${owner}/${repo}.git`, `HEAD:${ref}`],
    {
      cwd: dir,
      encoding: "utf8",
      timeout: 120_000,
      env: gitEnv(),
    },
  );
  const stderr = run.error ? `${run.stderr ?? ""}\n${run.error.message}` : (run.stderr ?? "");
  if (run.error?.code === "ETIMEDOUT" || run.signal === "SIGTERM") {
    return { outcome: "unreachable", why: "git push timed out" };
  }
  return classify({ ref, status: run.status ?? -1, stdout: run.stdout ?? "", stderr });
}

/** A throwaway repo with one empty commit, unrelated to purlis, to push from. */
function scratchRepo() {
  const dir = mkdtempSync(join(tmpdir(), "forge-live-probe-"));
  const git = (...args) => {
    const run = spawnSync("git", args, { cwd: dir, encoding: "utf8" });
    if (run.status !== 0) throw new Error(`git ${args[0]}: ${run.stderr}`);
  };
  git("init", "--quiet");
  git(
    "-c",
    "user.name=forge-live probe",
    "-c",
    "user.email=probe@example.invalid",
    "commit",
    "--quiet",
    "--allow-empty",
    "-m",
    "forge-live probe: a ruleset should have refused this",
  );
  return dir;
}

async function main() {
  const { TOKEN, OWNER, RUN_ID, OUTCOME, GITHUB_OUTPUT, GITHUB_STEP_SUMMARY } = process.env;
  const write = (file, text) => file && appendFileSync(file, text);
  if (!TOKEN) {
    console.log(
      "::notice title=forge-live (github)::not provisioned: the environment forge-live-github has no FORGE_LIVE_TOKEN, so nothing was tested on github",
    );
    write(GITHUB_STEP_SUMMARY, "### github: not provisioned (no `FORGE_LIVE_TOKEN`), nothing tested\n");
    write(GITHUB_OUTPUT, "go=false\n");
    return 0;
  }
  if (!/^[A-Za-z0-9-]+$/.test(OWNER ?? "") || !/^\d+$/.test(RUN_ID ?? "")) {
    console.log("::error title=forge-live probe::OWNER must be an org login and RUN_ID a number");
    return 1;
  }
  const token = await askAboutToken(OWNER, TOKEN);
  const renew = renewal(expiry(token.expires), new Date());
  if (renew) console.log(`::warning title=forge-live token::${renew}`);
  const pushes = [];
  if (token.outcome === "ok") {
    const dir = scratchRepo();
    try {
      for (const probe of probes(RUN_ID)) {
        let answer = push(dir, OWNER, probe);
        if (answer.outcome === "unreachable") answer = settle(answer, lsRemote(OWNER, probe));
        pushes.push({ ...probe, ...answer });
        console.log(`${OWNER}/${probe.repo} ${probe.ref}: ${answer.outcome} (${answer.why})`);
      }
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  }
  const { night, said } = judge({ owner: OWNER, token, pushes, renew });
  const text = said.join("\n");
  write(GITHUB_STEP_SUMMARY, `### github: enforcement probe, ${night}\n\n${text}\n\n`);
  if (OUTCOME) {
    writeFileSync(join(OUTCOME, "github.said"), `${text}\n`);
    if (night === "forge-unavailable") writeFileSync(join(OUTCOME, "github"), "forge-unavailable\n");
  }
  write(GITHUB_OUTPUT, `go=${night === "enforced"}\n`);
  if (night === "red") {
    console.log(`::error title=forge-live probe::${said.join(" ")}`);
    return 1;
  }
  if (night === "forge-unavailable") {
    console.log(`::notice title=forge-live (github)::forge-unavailable: nothing was tested on github`);
  }
  return 0;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? "").href) {
  process.exitCode = await main();
}
