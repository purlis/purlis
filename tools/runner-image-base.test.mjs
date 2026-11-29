// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The runner image's base, pulled by digest (#8248): its OS and apt layer is the `base` stage of
// `runner-image/Dockerfile`, built on main by `runner-image-base.yml` and pinned by digest in
// `runner-image/base.json`, so no pull request's run and no run of main asks Ubuntu's archive for
// anything. What `fixture-images.mjs` makes of that pin, and how the workflows are wired. Run with
// `node --test tools/`.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { archiveCause, baseOf, loadManifest, pinRefusal, sourceOf, withPin } from "./fixture-images.mjs";
import { refusals, triggers } from "./no-self-hosted-on-pull-request.test.mjs";
import { jobLines } from "./workflow-jobs.mjs";

const root = new URL("../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const DIGEST = `sha256:${"cd".repeat(32)}`;
const REF = `ghcr.io/purlis/purlis-runner-base@${DIGEST}`;

const dockerfile = [
  "ARG BASE=base",
  "FROM scratch AS programs",
  "ADD --checksum=sha256:00 https://example.test/gh.deb /gh.deb",
  "FROM ubuntu@sha256:11 AS base",
  "RUN apt-get update && apt-get install --yes git",
  "FROM ${BASE}",
  "COPY purlis /usr/local/bin/purlis",
  "",
].join("\n");
const base = {
  dockerfile: "runner-image/Dockerfile",
  target: "base",
  context: "runner-image",
  files: [],
  buildArgs: {},
  package: "purlis-runner-base",
  image: null,
};
const files = { "runner-image/Dockerfile": dockerfile };
const readFile = (path) => {
  if (!(path in files)) throw new Error(`no ${path}`);
  return files[path];
};
const withText = (text) => (path) => (path === "runner-image/Dockerfile" ? text : readFile(path));

test("the base's source is its Dockerfile through its stage, and not what is built on it", () => {
  const one = sourceOf(base, readFile);
  assert.match(one, /^sha256:[0-9a-f]{64}$/);
  const after = dockerfile.replace("COPY purlis /usr/local/bin/purlis", "COPY purlis /usr/bin/purlis\nUSER 10001");
  assert.equal(sourceOf(base, withText(after)), one, "a change to purlis's own layers moved the base's source");
  const apt = dockerfile.replace("install --yes git", "install --yes git tini");
  assert.notEqual(sourceOf(base, withText(apt)), one, "a change to the apt layer left the base's source");
  const programs = dockerfile.replace("sha256:00", "sha256:01");
  assert.notEqual(sourceOf(base, withText(programs)), one, "a change to a stage the base mounts left its source");
  assert.throws(() => sourceOf({ ...base, target: "nope" }, readFile), /no stage nope/);
});

test("the base's pin names its own package by digest", () => {
  assert.equal(pinRefusal("runner-base", REF, base), null);
  assert.match(pinRefusal("runner-base", `ghcr.io/purlis/purlis-parity-runner-base@${DIGEST}`, base), /not runner-base's package \(purlis-runner-base\)/);
  assert.match(pinRefusal("runner-base", "ghcr.io/purlis/purlis-runner-base:main", base), /by digest/);
  const next = withPin({ fixtures: { "runner-base": base } }, "runner-base", REF, readFile);
  assert.deepEqual(next.fixtures["runner-base"].image, { ref: REF, source: sourceOf(base, readFile) });
});

/** A fake `docker`: records each call, and answers or throws as `answers` says for its verb. */
function docker(answers = {}) {
  const calls = [];
  const run = (args) => {
    calls.push(args.join(" "));
    const answer = answers[args[0]];
    if (answer instanceof Error) throw answer;
    return answer ?? "";
  };
  return { calls, run };
}

test("a current pin is the base the runner image is built on, pulled by digest when asked", () => {
  const pinned = { ...base, image: { ref: REF, source: sourceOf(base, readFile) } };
  const quiet = docker();
  assert.deepEqual(baseOf({ name: "runner-base", fixture: pinned, readFile, docker: quiet.run }), { base: REF, how: "pinned", notice: `runner-base: ${REF}, by digest` });
  assert.deepEqual(quiet.calls, [], "pulled unasked");
  const d = docker();
  assert.equal(baseOf({ name: "runner-base", fixture: pinned, readFile, docker: d.run, pull: true }).base, REF);
  assert.deepEqual(d.calls, [`pull ${REF}`]);
});

test("a pinned base that will not pull is one cause, naming it", () => {
  const pinned = { ...base, image: { ref: REF, source: sourceOf(base, readFile) } };
  const d = docker({ pull: new Error("Error response from daemon: denied\n") });
  assert.throws(
    () => baseOf({ name: "runner-base", fixture: pinned, readFile, docker: d.run, pull: true, tries: 2, wait: () => {} }),
    /^Error: fixture image runner-base \(ghcr\.io\/purlis\/purlis-runner-base@sha256:[0-9a-f]+\) unavailable after 2 tries: .*denied/,
  );
  assert.equal(d.calls.length, 2);
});

test("a stale or missing pin builds the base in the job, from its own stage, and says why", () => {
  const stale = { ...base, image: { ref: REF, source: `sha256:${"0".repeat(64)}` } };
  const d = docker();
  const said = baseOf({ name: "runner-base", fixture: stale, readFile, docker: d.run, pull: true });
  assert.equal(said.base, "base");
  assert.equal(said.how, "built");
  assert.match(said.notice, /runner-base: built in this job from the base stage of runner-image\/Dockerfile, because .* changed since it was pinned; its apt layer asks Ubuntu's archive/);
  assert.deepEqual(d.calls, [], "nothing pulled for a base built here");
  assert.match(baseOf({ name: "runner-base", fixture: base, readFile, docker: d.run }).notice, /not pinned yet/);
});

test("a pin edited by hand to another package is refused before anything is pulled", () => {
  const ref = `ghcr.io/purlis/purlis-runner@${DIGEST}`;
  const pinned = { ...base, image: { ref, source: sourceOf(base, readFile) } };
  const d = docker();
  assert.throws(() => baseOf({ name: "runner-base", fixture: pinned, readFile, docker: d.run, pull: true }), /purlis-runner is not runner-base's package/);
  assert.deepEqual(d.calls, []);
});

test("a build whose apt could not reach the archive says the archive is the cause, and only then", () => {
  // What runs 46242047198 and 46242796504 printed (#8248).
  const outage = [
    "#8 170.3 Err:2 http://ports.ubuntu.com/ubuntu-ports resolute InRelease",
    "#8 170.3   Connection failed [IP: 185.125.190.81 80]",
    "#8 170.4 W: Some index files failed to download. They have been ignored, or old ones used instead.",
    "#8 171.0 E: Unable to locate package tini",
  ].join("\n");
  assert.match(archiveCause(outage), /^the Ubuntu archive is unreachable/);
  assert.match(archiveCause("E: Failed to fetch http://archive.ubuntu.com/ubuntu/pool/main/g/git/x.deb  Connection timed out"), /unreachable/);
  assert.equal(archiveCause("ERROR: failed to solve: process \"/bin/sh -c useradd purlis\" did not complete successfully: exit code: 9"), null);
  assert.equal(archiveCause("ERROR: failed to read dockerfile"), null);
});

// ---- What is committed ----

test("the committed base is the runner Dockerfile's base stage, in its own package", () => {
  const manifest = loadManifest((p) => read(p), "runner-image/base.json");
  assert.deepEqual(Object.keys(manifest.fixtures), ["runner-base"]);
  const committed = manifest.fixtures["runner-base"];
  assert.equal(committed.dockerfile, "runner-image/Dockerfile");
  assert.equal(committed.target, "base");
  assert.equal(committed.package, "purlis-runner-base");
  assert.deepEqual(committed.platforms, ["linux/amd64", "linux/arm64"]);
  if (committed.image !== null) assert.equal(pinRefusal("runner-base", committed.image.ref, committed), null);
  const text = read("runner-image/Dockerfile");
  const froms = text.split("\n").filter((l) => l.startsWith("FROM "));
  // The final stage is built on `BASE`, which is the base stage unless a pin is handed in.
  assert.equal(froms.at(-1), "FROM ${BASE}");
  assert.ok(text.split("\n").includes("ARG BASE=base"), "BASE does not default to the base stage");
  assert.ok(text.indexOf("ARG BASE=base") < text.indexOf("FROM "), "ARG BASE comes after the first FROM");
  assert.ok(froms.some((l) => / AS base$/.test(l)), "no base stage");
  // Everything that asks the archive is in the base stage, never in what is built on it.
  const own = text.slice(text.lastIndexOf("FROM ${BASE}"));
  assert.doesNotMatch(own, /apt-get|dpkg|ADD /, "the layers built on the base fetch packages");
});

// ---- The workflows ----

const workflow = read(".github/workflows/runner-image-base.yml");
const jobsOf = (text) => jobLines(text);
const MAIN_ONLY = "    if: needs.plan.outputs.publish == 'true' && github.ref == 'refs/heads/main' && github.event_name != 'pull_request'";

test("the base is pushed, attested and pinned only from main, by jobs that run no pull request's code", () => {
  assert.deepEqual(triggers(workflow), ["push", "pull_request", "schedule", "workflow_dispatch"]);
  assert.match(workflow, /^ {2}push:\n {4}branches: \[main\]$/m);
  assert.match(workflow, /^permissions: \{\}$/m);
  assert.deepEqual(refusals(workflow), []);
  const all = jobsOf(workflow);
  const writers = [...all].filter(([, body]) => body.some((l) => /: write$/.test(l.trim())));
  assert.deepEqual(writers.map(([name]) => name).sort(), ["attest", "index", "pin", "publish"]);
  for (const [name, body] of writers) {
    assert.ok(body.includes(MAIN_ONLY), `${name} runs where plan does not publish, or off main`);
    for (const line of body.filter((l) => l.trim().startsWith("ref:"))) {
      assert.equal(line.trim(), "ref: ${{ needs.plan.outputs.sha }}", name);
    }
    assert.ok(!body.some((l) => l.includes("pull_request.")), `${name} reads the pull request`);
  }
  const plan = all.get("plan").map((l) => l.trim());
  assert.ok(plan.some((l) => l.startsWith('if [ "$REF" = refs/heads/main ] && {')), "plan publishes off main");
  assert.ok(all.get("build").includes("      contents: read"));
  assert.ok(!all.get("build").some((l) => /: write$/.test(l.trim())), "the build of a pull request holds a write");
  // Only `attest` can mint the OIDC token its provenance is signed with.
  const minting = [...all].filter(([, body]) => body.some((l) => l.trim() === "id-token: write")).map(([n]) => n);
  assert.deepEqual(minting, ["attest"]);
});

test("the base is built for both architectures, each on its own, and indexed as the two built", () => {
  const build = jobsOf(workflow).get("build").join("\n");
  assert.match(build, /- arch: amd64\n {12}runner: ubuntu-24\.04\n/);
  assert.match(build, /- arch: arm64\n {12}runner: ubuntu-24\.04-arm\n/);
  assert.match(build, /target: base\n/);
  assert.match(build, /file: runner-image\/Dockerfile\n/);
  const index = jobsOf(workflow).get("index").join("\n");
  assert.ok(index.includes("skopeo inspect --raw --no-creds"), "the index is not checked to pull without signing in");
  assert.ok(index.includes('if [ "$children" != "$built" ]'), "the index is not held to the images built");
});

test("the pin waits on the base's provenance, pushes a branch, and opens no pull request", () => {
  const all = jobsOf(workflow);
  const pin = all.get("pin").join("\n");
  assert.ok(pin.includes("needs: [plan, attest]"), "the pin is pushed before the provenance verifies");
  assert.ok(all.get("attest").join("\n").includes("gh attestation verify"), "the provenance is not verified");
  assert.ok(!/gh pr (create|edit|list)/.test(pin));
  assert.ok(pin.includes("BRANCH=runner-image-base/pins"));
  assert.ok(pin.includes("tools/fixture-images.mjs --manifest runner-image/base.json pin runner-base"));
  assert.match(pin, /push --force-with-lease="refs\/heads\/\$BRANCH:\$seen"/);
  assert.ok(!/push --force(?!-with-lease)/.test(pin));
});

test("the pin a publish writes starts no publish of its own", () => {
  const lines = workflow.split("\n");
  const pushPaths = [];
  for (const line of lines.slice(lines.indexOf("  push:") + 1)) {
    if (/^ {2}\S/.test(line)) break;
    const m = /^ {6}- (.+)$/.exec(line);
    if (m) pushPaths.push(m[1]);
  }
  assert.ok(pushPaths.includes("runner-image/Dockerfile"));
  assert.ok(!pushPaths.some((p) => p.includes("base.json")), pushPaths.join(", "));
});

test("the released image is built on the pinned base only once its provenance verifies", () => {
  const image = jobsOf(read(".github/workflows/runner-image.yml")).get("image").join("\n");
  const resolve = image.indexOf("tools/fixture-images.mjs --manifest runner-image/base.json from runner-base");
  const verify = image.indexOf('gh attestation verify "oci://$base"');
  const build = image.indexOf("name: Build the runner image into a file");
  assert.ok(resolve > 0 && resolve < verify && verify < build, "the base is not resolved and verified before the build");
  assert.ok(image.includes(".github/workflows/runner-image-base.yml@refs/heads/main"), "the base's signer is not main's workflow");
  assert.ok(image.includes("--deny-self-hosted-runners"));
  assert.ok(image.includes("build-args: BASE=${{ steps.base.outputs.base }}"));
});

test("every CI build of the runner image starts from the pinned base", () => {
  const builds = [
    ["tests/parity/build-images.sh", read("tests/parity/build-images.sh")],
    ["ci.yml", read(".github/workflows/ci.yml")],
    ["operator.yml", read(".github/workflows/operator.yml")],
  ];
  for (const [name, text] of builds) {
    const code = text.split("\n").filter((l) => !l.trim().startsWith("#")).join("\n");
    assert.doesNotMatch(code, /docker (buildx )?build[^\n]*runner-image\/Dockerfile|file: runner-image\/Dockerfile/, `${name} builds the runner image around the pinned base`);
  }
  assert.ok(builds[0][1].includes("runner-image/build-here.sh"));
  assert.equal(builds[1][1].split("\n").filter((l) => l.includes("runner-image/build-here.sh") && !l.trim().startsWith("#")).length, 1, "Pool setup");
  assert.ok(builds[2][1].includes("runner-image/build-here.sh"));
  const here = read("runner-image/build-here.sh");
  assert.ok(here.includes("tools/fixture-images.mjs --manifest runner-image/base.json from runner-base --pull"));
  assert.ok(here.includes('--build-arg "BASE=$base"'));
  assert.ok(here.includes('node tools/fixture-images.mjs cause "$log"'), "a failed build does not name the archive");
});
