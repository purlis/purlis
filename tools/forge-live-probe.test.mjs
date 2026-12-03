// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The live nightly's enforcement probe (`tools/forge-live-probe.mjs`, A5 #8835): an accepted
// push turns the night red and names the ref; only four refusals by a rule let the night go on.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { test } from "node:test";

import {
  classify,
  expiry,
  gitEnv,
  judge,
  lookedUp,
  probes,
  renewal,
  settle,
  tokenAnswer,
} from "./forge-live-probe.mjs";

const OK = { outcome: "ok", why: "" };
const refusedByRule = (p) => ({ ...p, outcome: "refused", why: "[remote rejected] (push declined due to repository rule violations)" });

test("a night probes a branch outside live/** and a tag, on api and on queue", () => {
  assert.deepEqual(probes("42"), [
    { repo: "api", ref: "refs/heads/probe/42" },
    { repo: "api", ref: "refs/tags/probe-42" },
    { repo: "queue", ref: "refs/heads/probe/42" },
    { repo: "queue", ref: "refs/tags/probe-42" },
  ]);
});

test("an accepted push turns the night red and names the ref and the repo", () => {
  const pushes = probes("42").map(refusedByRule);
  pushes[1] = { ...pushes[1], outcome: "accepted", why: "[new tag]" };
  const { night, said } = judge({ owner: "fixtures", token: OK, pushes });
  assert.equal(night, "red");
  const text = said.join("\n");
  assert.match(text, /Accepted:\*\* `refs\/tags\/probe-42` on `fixtures\/api`/);
  assert.doesNotMatch(text, /refs\/heads\/probe\/42/, "only the accepted ref is named");
});

test("a push git calls a success is accepted, whatever it printed", () => {
  const ref = "refs/heads/probe/42";
  assert.equal(
    classify({ ref, status: 0, stdout: `*\tHEAD:${ref}\t[new branch]\nDone\n` }).outcome,
    "accepted",
  );
  assert.equal(classify({ ref, status: 0 }).outcome, "accepted");
});

test("four refusals by a rule let the night go on", () => {
  const ref = "refs/heads/probe/42";
  const answer = classify({
    ref,
    status: 1,
    stdout: `To https://github.com/fixtures/api.git\n!\tHEAD:${ref}\t[remote rejected] (push declined due to repository rule violations)\nDone\n`,
    stderr: `remote: error: GH013: Repository rule violations found for ${ref}.\n`,
  });
  assert.equal(answer.outcome, "refused");
  const { night } = judge({ owner: "fixtures", token: OK, pushes: probes("42").map(refusedByRule) });
  assert.equal(night, "enforced");
});

test("a refusal that is not a rule's proves nothing and turns the night red", () => {
  const ref = "refs/heads/probe/42";
  const answer = classify({
    ref,
    status: 128,
    stderr:
      "remote: Permission to fixtures/api.git denied to bot.\nfatal: unable to access 'https://github.com/fixtures/api.git/': The requested URL returned error: 403\n",
  });
  assert.equal(answer.outcome, "denied");
  const pushes = probes("42").map(refusedByRule);
  pushes[0] = { ...pushes[0], ...answer };
  const { night, said } = judge({ owner: "fixtures", token: OK, pushes });
  assert.equal(night, "red");
  assert.match(said.join("\n"), /not by a rule: `refs\/heads\/probe\/42`/);
});

test("a forge that cannot be reached is forge-unavailable, not red", () => {
  const ref = "refs/tags/probe-42";
  const answer = classify({
    ref,
    status: 128,
    stderr: "fatal: unable to access 'https://github.com/fixtures/api.git/': Could not resolve host: github.com\n",
  });
  assert.equal(answer.outcome, "unreachable");
  const pushes = probes("42").map(refusedByRule);
  pushes[3] = { ...pushes[3], ...answer };
  assert.equal(judge({ owner: "fixtures", token: OK, pushes }).night, "forge-unavailable");
  assert.equal(
    judge({ owner: "fixtures", token: { outcome: "unreachable", why: "ENOTFOUND" } }).night,
    "forge-unavailable",
  );
});

test("an accepted push is red even when another could not reach the forge", () => {
  const pushes = probes("42").map(refusedByRule);
  pushes[0] = { ...pushes[0], outcome: "unreachable", why: "timed out" };
  pushes[2] = { ...pushes[2], outcome: "accepted", why: "[new branch]" };
  const { night, said } = judge({ owner: "fixtures", token: OK, pushes });
  assert.equal(night, "red");
  assert.match(said.join("\n"), /`refs\/heads\/probe\/42` on `fixtures\/queue`/);
});

test("a token GitHub refuses turns the night red and says to renew it", () => {
  const { night, said } = judge({ owner: "fixtures", token: { outcome: "refused", why: "HTTP 401" } });
  assert.equal(night, "red");
  assert.match(said.join("\n"), /--rotate/);
});

test("the token's expiry is read in either of GitHub's forms", () => {
  assert.equal(expiry("2026-12-18 04:29:00 UTC")?.toISOString(), "2026-12-18T04:29:00.000Z");
  assert.equal(expiry("2026-12-18 04:29:00 -0800")?.toISOString(), "2026-12-18T12:29:00.000Z");
  assert.equal(expiry(null), null);
  assert.equal(expiry("next Tuesday"), null);
});

test("from 14 days before expiry the night says by when to renew", () => {
  const now = new Date("2026-12-04T04:29:00Z");
  assert.equal(renewal(new Date("2026-12-19T04:29:00Z"), now), null, "15 days left");
  assert.match(renewal(new Date("2026-12-18T04:29:00Z"), now), /^Renew by 2026-12-18: .* 14 day/);
  assert.match(renewal(new Date("2026-12-01T00:00:00Z"), now), /^The token expired on 2026-12-01/);
  assert.equal(renewal(null, now), null, "a token with no expiry");
  const { night, said } = judge({
    owner: "fixtures",
    token: OK,
    pushes: probes("42").map(refusedByRule),
    renew: "Renew by 2026-12-18",
  });
  assert.equal(night, "enforced", "a warning alone does not stop the night");
  assert.equal(said[0], "- Renew by 2026-12-18");
});

test("a push whose answer was lost but whose ref is on the forge is accepted, and named", () => {
  const ref = "refs/tags/probe-42";
  const lost = classify({
    ref,
    status: 128,
    stderr: "error: RPC failed; HTTP 502 curl 22 The requested URL returned error: 502\nfatal: the remote end hung up unexpectedly\n",
  });
  assert.equal(lost.outcome, "unreachable");
  const there = lookedUp({ ref, status: 0, stdout: `0123abcd\t${ref}\n` });
  assert.equal(there.outcome, "present");
  const answer = settle(lost, there);
  assert.equal(answer.outcome, "accepted");
  const pushes = probes("42").map(refusedByRule);
  pushes[1] = { ...pushes[1], ...answer };
  const { night, said } = judge({ owner: "fixtures", token: OK, pushes });
  assert.equal(night, "red");
  assert.match(said.join("\n"), /Accepted:\*\* `refs\/tags\/probe-42` on `fixtures\/api`/);
});

test("a push whose answer was lost and whose ref is not on the forge stays forge-unavailable", () => {
  const ref = "refs/heads/probe/42";
  const lost = { outcome: "unreachable", why: "git push timed out" };
  const absent = lookedUp({ ref, status: 0, stdout: "0123abcd\trefs/heads/probe/421\n" });
  assert.equal(absent.outcome, "absent", "only the exact ref counts");
  const answer = settle(lost, absent);
  assert.deepEqual(answer, lost);
  const pushes = probes("42").map(refusedByRule);
  pushes[0] = { ...pushes[0], ...answer };
  const { night, said } = judge({ owner: "fixtures", token: OK, pushes });
  assert.equal(night, "forge-unavailable");
  assert.doesNotMatch(said.join("\n"), /may exist/);
});

test("a lost push the forge cannot be asked about again names the ref as may exist", () => {
  const ref = "refs/heads/probe/42";
  const lost = { outcome: "unreachable", why: "git push timed out" };
  const unasked = lookedUp({
    ref,
    status: 128,
    stderr: "fatal: unable to access 'https://github.com/fixtures/queue.git/': Could not resolve host: github.com\n",
  });
  assert.equal(unasked.outcome, "unreachable");
  const answer = settle(lost, unasked);
  assert.equal(answer.outcome, "unreachable");
  const pushes = probes("42").map(refusedByRule);
  pushes[2] = { ...pushes[2], ...answer };
  const { night, said } = judge({ owner: "fixtures", token: OK, pushes });
  assert.equal(night, "forge-unavailable");
  assert.match(said.join("\n"), /`refs\/heads\/probe\/42` on `fixtures\/queue` may exist/);
});

test("an answered push is never second-guessed by ls-remote", () => {
  const refused = refusedByRule({ repo: "api", ref: "refs/heads/probe/42" });
  assert.equal(settle(refused, { outcome: "present", why: "" }), refused);
});

test("a rate-limited API answer is forge-unavailable, not a refused token", () => {
  const headers = (h) => (name) => h[name] ?? null;
  assert.equal(tokenAnswer(403, headers({ "x-ratelimit-remaining": "0" })).outcome, "unreachable");
  assert.equal(tokenAnswer(429, headers({ "retry-after": "60" })).outcome, "unreachable");
  assert.equal(tokenAnswer(403, headers({ "x-ratelimit-remaining": "4999" })).outcome, "refused");
  assert.equal(tokenAnswer(401, headers({ "retry-after": "60" })).outcome, "refused");
  assert.equal(tokenAnswer(503, headers({})).outcome, "unreachable");
  assert.equal(tokenAnswer(200, headers({})).outcome, "ok");
  const { night, said } = judge({
    owner: "fixtures",
    token: tokenAnswer(403, headers({ "x-ratelimit-remaining": "0" })),
  });
  assert.equal(night, "forge-unavailable");
  assert.doesNotMatch(said.join("\n"), /rotate/);
});

test("the token's credential helper answers for github.com and for no other host", () => {
  const env = gitEnv({
    PATH: process.env.PATH,
    HOME: process.env.HOME,
    GIT_CONFIG_GLOBAL: "/dev/null",
    GIT_CONFIG_NOSYSTEM: "1",
    TOKEN: "not-a-real-token",
  });
  const fill = (host) =>
    spawnSync("git", ["credential", "fill"], {
      input: `protocol=https\nhost=${host}\n\n`,
      encoding: "utf8",
      env,
    });
  const github = fill("github.com");
  assert.equal(github.status, 0, github.stderr);
  assert.match(github.stdout, /^password=not-a-real-token$/m);
  const other = fill("gitlab.com");
  assert.doesNotMatch(other.stdout, /not-a-real-token/, "the token goes to github.com only");
});
