// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The live nightly's enforcement probe (`tools/forge-live-probe.mjs`, A5 #8835): an accepted
// push turns the night red and names the ref; only four refusals by a rule let the night go on.

import assert from "node:assert/strict";
import { test } from "node:test";

import { classify, expiry, judge, probes, renewal } from "./forge-live-probe.mjs";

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
