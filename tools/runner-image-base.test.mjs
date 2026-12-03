// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The runner image's base, pulled by digest (#8248): its OS and apt layer is the `base` stage of
// `runner-image/Dockerfile`, built on main by `runner-image-base.yml` and pinned by digest in
// `runner-image/base.json`, so no pull request's run and no run of main asks Ubuntu's archive for
// anything. What `fixture-images.mjs` makes of that pin, and how the workflows are wired. Run with
// `node --test tools/`.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { chmodSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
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

test("a stale or missing pin is not used, and says why, true for every build that asks for it", () => {
  const stale = { ...base, image: { ref: REF, source: `sha256:${"0".repeat(64)}` } };
  const d = docker();
  const said = baseOf({ name: "runner-base", fixture: stale, readFile, docker: d.run, pull: true });
  assert.equal(said.base, "base");
  assert.equal(said.how, "built");
  assert.match(said.notice, /^runner-base: its pin is not used, because .* changed since it was pinned, so this job asks Ubuntu's archive for what the base stage of runner-image\/Dockerfile holds$/);
  // The operator image asks for the pin too, and builds no stage of the runner image's (#8453).
  assert.doesNotMatch(said.notice, /built/);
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

test("a pin for a fixture the manifest lacks names the manifest it read", () => {
  let said = "";
  try {
    execFileSync("node", ["tools/fixture-images.mjs", "--manifest", "runner-image/base.json", "pin", "nope", REF], { cwd: new URL(".", root), encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] });
    assert.fail("a pin for no fixture was written");
  } catch (error) {
    said = String(error.stderr);
  }
  assert.match(said, /^::error::no fixture nope in runner-image\/base\.json$/m);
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

test("no job of the base's workflow restores or saves a cache", () => {
  // A cache a pull request's run saved could be restored into main's build, and so reach the
  // base every image is built on. `package-manager-cache: false` is the one mention allowed.
  const code = workflow.split("\n").filter((l) => !l.trim().startsWith("#"));
  const caching = code.filter((l) => /cache/i.test(l) && l.trim() !== "package-manager-cache: false");
  assert.deepEqual(caching, []);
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

/** The script of the step holding the line `key` (`id: base`, `name: …`) in a job's lines, dedented. */
function stepScript(body, key) {
  const at = body.findIndex((l) => l.trim().replace(/^- /, "") === key);
  assert.ok(at >= 0, `no step with ${key}`);
  const run = body.findIndex((l, i) => i > at && l.trim() === "run: |");
  const indent = body[run].indexOf("run:") + 2;
  const script = [];
  for (const line of body.slice(run + 1)) {
    if (line.trim() !== "" && line.search(/\S/) < indent) break;
    script.push(line.slice(indent));
  }
  return script.join("\n");
}

/**
 * Runs the runner image's `base` step with `PUBLISH` set, a `node` that answers the pin and a `gh`
 * that verifies anything, both on `PATH` and both recording their calls: `{ base, calls }`.
 */
function runBaseStep(publish) {
  const body = jobsOf(read(".github/workflows/runner-image.yml")).get("image");
  const dir = mkdtempSync(join(tmpdir(), "runner-image-base-step-"));
  const calls = join(dir, "calls");
  writeFileSync(calls, "");
  for (const [program, answer] of [["node", REF], ["gh", ""]]) {
    writeFileSync(join(dir, program), `#!/bin/sh\necho "${program} $*" >> "${calls}"\necho "${answer}"\n`);
    chmodSync(join(dir, program), 0o755);
  }
  const output = join(dir, "output");
  writeFileSync(output, "");
  execFileSync("bash", ["-c", stepScript(body, "id: base")], {
    env: { PATH: `${dir}:${process.env.PATH}`, PUBLISH: publish, RUNNER_TEMP: dir, GITHUB_OUTPUT: output, GITHUB_REPOSITORY: "purlis/purlis", GITHUB_SERVER_URL: "https://github.com" },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const base = /^base=(.*)$/m.exec(readFileSync(output, "utf8"))?.[1];
  return { base, calls: readFileSync(calls, "utf8").trim().split("\n").filter(Boolean) };
}

test("a release builds its base fresh from the archive, and never takes the pin", () => {
  const { base, calls } = runBaseStep("true");
  assert.equal(base, "base", "the release's image is built on the pinned base");
  assert.deepEqual(calls, [], "the release asked for the pin, or verified it");
});

test("a CI build of the runner image takes the pin, once its provenance verifies", () => {
  const { base, calls } = runBaseStep("false");
  assert.equal(base, REF);
  assert.match(calls[0] ?? "", /^node tools\/fixture-images\.mjs --manifest runner-image\/base\.json from runner-base$/);
  assert.match(calls[1] ?? "", /^gh attestation verify oci:\/\/\S+ --repo purlis\/purlis --cert-identity https:\/\/github\.com\/purlis\/purlis\/\.github\/workflows\/runner-image-base\.yml@refs\/heads\/main --deny-self-hosted-runners$/);
});

test("the runner image is built on the base its step names, once that is settled", () => {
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

// What runs 46242047198 and 46242796504 printed (#8248).
const OUTAGE = [
  "#8 170.3 Err:2 http://ports.ubuntu.com/ubuntu-ports resolute InRelease",
  "#8 170.3   Connection failed [IP: 185.125.190.81 80]",
  "#8 170.4 W: Some index files failed to download. They have been ignored, or old ones used instead.",
  "#8 171.0 E: Unable to locate package tini",
].join("\n");

/**
 * Runs the step `name` of `job` in `file` after its build failed, with a `docker` whose
 * `buildx history logs` prints `log` (or fails, when `log` is null): what the step printed.
 */
function runCauseStep(file, job, name, log) {
  const body = jobsOf(read(file)).get(job);
  const dir = mkdtempSync(join(tmpdir(), "runner-image-cause-"));
  const answer = log === null ? "exit 1" : `cat "${join(dir, "said")}"`;
  if (log !== null) writeFileSync(join(dir, "said"), log);
  writeFileSync(join(dir, "docker"), `#!/bin/sh\n[ "$*" = "buildx history logs" ] || exit 2\n${answer}\n`);
  chmodSync(join(dir, "docker"), 0o755);
  return execFileSync("bash", ["-c", stepScript(body, `name: ${name}`)], {
    cwd: new URL(".", root),
    env: { PATH: `${dir}:${process.env.PATH}`, RUNNER_TEMP: dir },
    encoding: "utf8",
  });
}

const APT_BUILDS = [
  [".github/workflows/runner-image.yml", "image", "build", "the runner image"],
  [".github/workflows/runner-image-base.yml", "build", "build", "the runner image's base"],
];

test("a build of the apt layer that could not reach the archive names that cause, and only then", () => {
  for (const [file, job, id, what] of APT_BUILDS) {
    const body = jobsOf(read(file)).get(job);
    const at = body.findIndex((l) => l.trim() === `id: ${id}`);
    const cause = body.findIndex((l) => l.trim() === "- name: Why the build failed");
    assert.ok(at >= 0 && cause > at, `${file}: no step after the build says why it failed`);
    assert.equal(body[cause + 1].trim(), `if: failure() && steps.${id}.outcome == 'failure'`, file);
    const named = runCauseStep(file, job, "Why the build failed", OUTAGE);
    assert.match(named, /^::error title=The Ubuntu archive is unreachable::the Ubuntu archive is unreachable/m, file);
    for (const log of ["ERROR: failed to solve: process \"/bin/sh -c useradd purlis\" did not complete successfully: exit code: 9", null]) {
      const own = runCauseStep(file, job, "Why the build failed", log);
      assert.doesNotMatch(own, /archive/, `${file}: ${log}`);
      assert.match(own, new RegExp(`^::error title=${what} did not build::`, "im"), file);
    }
  }
});
