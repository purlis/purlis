// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { commitsThatFit, digestOfTag, newestPublished, provenanceHolds, pullToken } from "./operator-image-for-release.mjs";

/** GitHub's answers for a history, newest first, whose operator files `last` changed last. */
const github = (history, last) => (path) => {
  if (path.includes("&path=")) return [{ sha: path.includes("rust-toolchain") ? "older" : last }];
  return path.endsWith("&page=1") ? history.map((sha) => ({ sha })) : [];
};

test("the commits that fit end with the last that changed an operator file", () => {
  const fit = (last) => commitsThatFit({ repo: "o/r", sha: "d", api: github(["d", "c", "b", "a"], last) });
  assert.deepEqual(fit("b"), ["d", "c", "b"]);
  assert.deepEqual(fit("d"), ["d"]);
  assert.throws(() => fit("elsewhere"), /isn't among the 4 commits/);
});

const newest = (over) =>
  newestPublished({
    commits: ["c", "b", "a"],
    digestOf: async (commit) => ({ b: "digest-b", a: "digest-a" })[commit] ?? null,
    published: () => true,
    ...over,
  });

test("a release takes the newest published image that fits", async () => {
  assert.deepEqual(await newest({}), { commit: "b", digest: "digest-b" });
  assert.equal(await newest({ commits: ["c"] }), null);
});

test("an image whose provenance doesn't verify is passed over", async () => {
  assert.deepEqual(await newest({ published: (commit) => commit !== "b" }), { commit: "a", digest: "digest-a" });
  assert.equal(await newest({ published: () => false }), null);
});

test("a tag that isn't there is no image, and any other answer stops the release", async () => {
  const digest = `sha256:${"a".repeat(64)}`;
  const answering = (status, named) => async () => ({
    status,
    headers: new Headers(named ? { "docker-content-digest": named } : {}),
    json: async () => ({ token: "t" }),
  });
  const repository = "purlis/purlis-cluster-operator";
  const ask = (get) => digestOfTag({ repository, tag: "sha-x", token: "t", get });
  assert.equal(await ask(answering(200, digest)), digest);
  assert.equal(await ask(answering(404)), null);
  await assert.rejects(ask(answering(500)), /answered 500/);
  await assert.rejects(ask(answering(200)), /no digest/);
  assert.equal(await pullToken({ repository, get: answering(200) }), "t");
  await assert.rejects(pullToken({ repository, get: answering(503) }), /answered 503/);
});

test("only a real mismatch of provenance is passed over, and a check that failed is an error", () => {
  const failed = (stderr) => Object.assign(new Error("gh failed"), { stderr });
  /** Asks with a gh whose answers are, in turn, `answers`: text, or an error it throws. */
  const holds = (...answers) => {
    const asked = [];
    const gh = (args) => {
      asked.push(args);
      const answer = answers[asked.length - 1];
      if (answer instanceof Error) throw answer;
      return answer;
    };
    const image = "ghcr.io/o/i";
    return { answer: () => provenanceHolds({ image, repo: "o/r", commit: "c", digest: "sha256:d", gh }), asked };
  };
  const kept = JSON.stringify({ attestations: [{}] });
  const good = holds(kept, "");
  assert.equal(good.answer(), true);
  const words = good.asked[1].join(" ");
  assert.match(words, /operator-image\.yml@refs\/heads\/main --source-ref refs\/heads\/main --source-digest c --deny-self-hosted-runners$/);
  // None kept, and one that verifies as the repository's own but not as that workflow's.
  assert.equal(holds(JSON.stringify({ attestations: [] })).answer(), false);
  assert.equal(holds(failed("gh: Not Found (HTTP 404)")).answer(), false);
  assert.equal(holds(kept, failed("no"), "", failed("no")).answer(), false);
  // A strict question that failed once and is then answered.
  assert.equal(holds(kept, failed("reset"), "", "").answer(), true);
  assert.throws(holds(failed("gh: Server Error (HTTP 502)")).answer, /gh failed/);
  assert.throws(holds(kept, failed("reset"), failed("reset")).answer, /gh failed/);
});

const release = readFileSync(new URL("../.github/workflows/release.yml", import.meta.url), "utf8");

test("the build compiles the image in, and stops where the app doesn't hold it", () => {
  assert.match(release, /\n {4}needs: \[plan, keys, operator-image\]\n/);
  assert.match(release, /\n {10}PURLIS_OPERATOR_IMAGE: \$\{\{ needs\.operator-image\.outputs\.image \}\}\n/);
  assert.match(release, /grep -qaF "\$OPERATOR_IMAGE" "target\/\$PROFILE\/purlis-app"/);
});

test("no image that fits stops a stable release, and any other build goes on without one", () => {
  const step = release.split("      - name: The newest published operator image that fits\n")[1].split("\n  build:\n")[0];
  const script = step.split("        run: |\n")[1].replace(/^ {10}/gm, "");
  const run = (channel, found) => {
    const dir = mkdtempSync(join(tmpdir(), "operator-image-"));
    try {
      // A stand-in node: it keeps the minutes it was given and answers as the tool would.
      const answer = found ? "echo ghcr.io/o/i@sha256:d" : "exit 1";
      writeFileSync(join(dir, "node"), `#!/bin/sh\necho "$3" > "${dir}/minutes"\n${answer}\n`, { mode: 0o755 });
      const [out, summary] = [join(dir, "out"), join(dir, "summary")];
      const ended = spawnSync("bash", ["-c", script], {
        encoding: "utf8",
        env: { PATH: `${dir}:${process.env.PATH}`, SHA: "c", CHANNEL: channel, GITHUB_OUTPUT: out, GITHUB_STEP_SUMMARY: summary },
      });
      const read = (file) => (existsSync(file) ? readFileSync(file, "utf8") : "");
      return { status: ended.status, said: ended.stdout, out: read(out), summary: read(summary), minutes: read(join(dir, "minutes")).trim() };
    } finally {
      rmSync(dir, { recursive: true });
    }
  };
  for (const [channel, minutes] of [["stable", "100"], ["dev", "0"]]) {
    const found = run(channel, true);
    assert.deepEqual([found.status, found.out, found.minutes], [0, "image=ghcr.io/o/i@sha256:d\n", minutes]);
    assert.match(found.summary, /this build installs/);
  }
  const stable = run("stable", false);
  assert.deepEqual([stable.status, stable.out], [1, ""]);
  assert.match(stable.said, /^::error /m);
  assert.match(stable.summary, /this release stops/);
  const dev = run("dev", false);
  assert.deepEqual([dev.status, dev.out], [0, "image=\n"]);
  assert.match(dev.said, /^::warning /m);
  assert.match(dev.summary, /names no image/);
});
