// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The cluster operator image's certificates in CI, from the pinned runner base (#8248's sequel):
// every CI build of `operator/Dockerfile` copies its CA bundle out of the runner base that
// `runner-image/base.json` pins by digest, so none of them asks Ubuntu's archive; the published
// image still installs `ca-certificates` from the archive on the day it is built (ADR 0078 as
// amended 2026-11-30, D-8248-4). Run with `node --test tools/`.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { jobLines } from "./workflow-jobs.mjs";

const root = new URL("../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const REF = `ghcr.io/purlis/purlis-runner-base@sha256:${"cd".repeat(32)}`;
const APT = /\bapt(-get)?\b|\bdpkg\b/;

/**
 * The stages of a Dockerfile, in order: `{ from, name, body }`, where `from` is the `FROM`'s
 * image with any `--platform=` left out, `name` its `AS` name (in any case) and `body` its
 * instructions, comments and blank lines left out.
 */
function stages(text) {
  const all = [];
  for (const line of text.split("\n")) {
    if (line.trim() === "" || line.trim().startsWith("#")) continue;
    const from = /^FROM\s+(?:--platform=\S+\s+)?(\S+)(?:\s+AS\s+(\S+))?\s*$/i.exec(line);
    if (from) all.push({ from: from[1], name: from[2]?.toLowerCase() ?? null, body: [] });
    else all.at(-1)?.body.push(line);
  }
  return all;
}

const dockerfile = read("operator/Dockerfile");
const named = (name) => {
  const stage = stages(dockerfile).find((s) => s.name === name);
  assert.ok(stage, `operator/Dockerfile has no stage ${name}`);
  return stage;
};
const RUN = /^RUN\b/i;

test("the image is built on the stage CERTIFICATES names, the archive's unless a build says otherwise", () => {
  assert.match(dockerfile, /^ARG CERTIFICATES=archive$/m);
  assert.equal(stages(dockerfile).at(-1).from, "${CERTIFICATES}");
});

test("the pinned stage runs nothing: it copies the CA bundle out of the runner base onto Ubuntu", () => {
  const pinned = named("pinned");
  assert.deepEqual(pinned.body, ["COPY --from=runner-base /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt"]);
  assert.equal(named("runner-base").from, "${RUNNER_BASE}");
  // The C library the binary runs on is still Ubuntu's, by the digest Dependabot moves.
  const os = named(pinned.from);
  assert.match(os.from, /^ubuntu:26\.04@sha256:[0-9a-f]{64}$/);
  assert.equal(os.body.filter((l) => RUN.test(l)).length, 0, `the ${pinned.from} stage under pinned runs something`);
});

test("the archive stage installs ca-certificates, as the published image does", () => {
  const archive = named("archive");
  assert.equal(archive.from, named("pinned").from, "the two ways start from different images");
  assert.match(archive.body.join("\n"), /apt-get install --yes --no-install-recommends ca-certificates/);
});

test("the image built on either is the operator alone, as a numbered user", () => {
  const last = stages(dockerfile).at(-1).body;
  assert.ok(last.includes("COPY --chmod=0755 purlis-cluster-operator /usr/local/bin/purlis-cluster-operator"), last.join("\n"));
  assert.ok(last.includes("USER 65532:65532"), last.join("\n"));
  assert.ok(last.includes('ENTRYPOINT ["/usr/local/bin/purlis-cluster-operator"]'), last.join("\n"));
  assert.equal(last.filter((l) => RUN.test(l)).length, 0, "the operator's own layer runs something");
});

// ---- The build CI runs: operator/build-here.sh ----

/**
 * Runs `operator/build-here.sh` with a `node` that answers `from runner-base` with `base` and a
 * `docker` that records its arguments and exits `dockerExit`: `{ status, docker, out }`.
 */
function buildHere(base, dockerExit = 0, { runnerTemp = true } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "operator-build-here-"));
  const calls = join(dir, "calls");
  writeFileSync(calls, "");
  const realNode = process.execPath;
  writeFileSync(
    join(dir, "node"),
    `#!/bin/sh\necho "node $*" >> "${calls}"\ncase "$*" in *" from runner-base"*) echo "${base}" ;; *) exec "${realNode}" "$@" ;; esac\n`,
  );
  writeFileSync(join(dir, "docker"), `#!/bin/sh\necho "docker $*" >> "${calls}"\necho "E: Failed to fetch http://security.ubuntu.com/ubuntu/dists/resolute-security/InRelease  Unable to connect" \nexit ${dockerExit}\n`);
  writeFileSync(join(dir, "sleep"), "#!/bin/sh\n");
  for (const p of ["node", "docker", "sleep"]) chmodSync(join(dir, p), 0o755);
  const run = spawnSync("bash", ["operator/build-here.sh", join(dir, "context"), "purlis-cluster-operator:test"], {
    cwd: new URL(".", root),
    env: { PATH: `${dir}:${process.env.PATH}`, ...(runnerTemp ? { RUNNER_TEMP: dir } : {}), TMPDIR: dir },
    encoding: "utf8",
  });
  const lines = readFileSync(calls, "utf8").trim().split("\n").filter(Boolean);
  return { status: run.status, out: run.stdout + run.stderr, node: lines.filter((l) => l.startsWith("node ")), docker: lines.filter((l) => l.startsWith("docker ")) };
}

test("CI's build of the operator image is handed the pinned runner base, pulled by digest", () => {
  const { status, node, docker, out } = buildHere(REF);
  assert.equal(status, 0, out);
  assert.equal(node[0], "node tools/fixture-images.mjs --manifest runner-image/base.json from runner-base --pull");
  assert.equal(docker.length, 1, docker.join("\n"));
  assert.ok(docker[0].includes("--build-arg CERTIFICATES=pinned"), docker[0]);
  assert.ok(docker[0].includes(`--build-arg RUNNER_BASE=${REF}`), docker[0]);
  assert.ok(docker[0].includes("--file operator/Dockerfile"), docker[0]);
  assert.ok(docker[0].endsWith("/context"), `the context is not the one folder: ${docker[0]}`);
});

test("a build on a laptop, with no runner's temporary folder, builds as CI's does", () => {
  const { status, docker, out } = buildHere(REF, 0, { runnerTemp: false });
  assert.equal(status, 0, out);
  assert.ok(docker[0]?.includes("--build-arg CERTIFICATES=pinned"), out);
});

test("with no current pin it installs from the archive, and warns that it did", () => {
  const { status, docker, out } = buildHere("base");
  assert.equal(status, 0, out);
  assert.ok(!docker[0].includes("CERTIFICATES=pinned"), docker[0]);
  assert.match(out, /^::warning title=The operator image's certificates fetched here::/m);
});

test("a build whose apt could not reach the archive names that cause, after four tries", () => {
  const { status, docker, out } = buildHere("base", 1);
  assert.notEqual(status, 0);
  assert.equal(docker.length, 4);
  assert.match(out, /^::error title=The Ubuntu archive is unreachable::/m);
});

test("every CI build of the operator image goes through operator/build-here.sh", () => {
  const code = (text) => text.split("\n").filter((l) => !l.trim().startsWith("#")).join("\n");
  for (const path of [".github/workflows/operator.yml", ".github/workflows/ci.yml", "tests/kind-cluster/up.sh"]) {
    assert.doesNotMatch(code(read(path)), /docker (buildx )?build[^\n]*operator\/Dockerfile|--file operator\/Dockerfile|file: operator\/Dockerfile/, `${path} builds the operator image around the pin`);
  }
  assert.match(code(read(".github/workflows/operator.yml")), /operator\/build-here\.sh "\$RUNNER_TEMP\/operator" purlis-cluster-operator:e2e/);
  assert.match(code(read("tests/kind-cluster/up.sh")), /operator\/build-here\.sh "\$context" "localhost:\$port\/purlis-cluster-operator:scenario"/);
  assert.match(code(read(".github/workflows/ci.yml")), /tests\/kind-cluster\/up\.sh /);
});

// ---- operator-image.yml: a pull request's build, and the published one ----

/** The script of the step named `name` in `job`'s lines, dedented. */
function stepScript(body, name) {
  const at = body.findIndex((l) => l.trim() === `- name: ${name}`);
  assert.ok(at >= 0, `no step named ${name}`);
  const run = body.findIndex((l, i) => i > at && l.trim() === "run: |");
  const indent = body[run].indexOf("run:") + 2;
  const script = [];
  for (const line of body.slice(run + 1)) {
    if (line.trim() !== "" && line.search(/\S/) < indent) break;
    script.push(line.slice(indent));
  }
  return script.join("\n");
}

const STEP = "Where the image's certificates come from";

/** Runs operator-image.yml's certificates step with `PUBLISH`: `{ args, calls }`. */
function certificatesStep(publish) {
  const body = jobLines(read(".github/workflows/operator-image.yml")).get("image");
  const dir = mkdtempSync(join(tmpdir(), "operator-image-certificates-"));
  const calls = join(dir, "calls");
  writeFileSync(calls, "");
  for (const [program, answer] of [["node", REF], ["gh", ""]]) {
    writeFileSync(join(dir, program), `#!/bin/sh\necho "${program} $*" >> "${calls}"\n[ -z "$GH_TOKEN" ] || echo "${program} saw the token" >> "${calls}"\necho "${answer}"\n`);
    chmodSync(join(dir, program), 0o755);
  }
  const output = join(dir, "output");
  writeFileSync(output, "");
  execFileSync("bash", ["-c", stepScript(body, STEP)], {
    env: { ...stepEnv(body, STEP), PATH: `${dir}:${process.env.PATH}`, PUBLISH: publish, GITHUB_OUTPUT: output, GITHUB_REPOSITORY: "purlis/purlis", GITHUB_SERVER_URL: "https://github.com" },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const said = readFileSync(output, "utf8");
  const args = /^args<<(\S+)\n([\s\S]*?)\n\1$/m.exec(said)?.[2].split("\n");
  const outputs = Object.fromEntries([...said.replace(/^\w+<<(\S+)\n[\s\S]*?\n\1$/gm, "").matchAll(/^(\w+)=(.*)$/gm)].map((m) => [m[1], m[2]]));
  const lines = readFileSync(calls, "utf8").trim().split("\n").filter(Boolean);
  return { args, outputs, calls: lines.filter((l) => !l.endsWith(" saw the token")), sawToken: lines.filter((l) => l.endsWith(" saw the token")).map((l) => l.split(" ")[0]) };
}

test("the published operator image installs its certificates fresh, and never takes the pin", () => {
  const { args, calls } = certificatesStep("true");
  assert.deepEqual(args, ["CERTIFICATES=archive"]);
  assert.deepEqual(calls, [], "the publish asked for the pin, or verified it");
});

test("a pull request's build of the operator image takes the pin, once its provenance verifies", () => {
  const { args, calls } = certificatesStep("false");
  assert.deepEqual(args, ["CERTIFICATES=pinned", `RUNNER_BASE=${REF}`]);
  assert.equal(calls[0], "node tools/fixture-images.mjs --manifest runner-image/base.json from runner-base");
  assert.match(calls[1] ?? "", /^gh attestation verify oci:\/\/\S+ --repo purlis\/purlis --cert-identity https:\/\/github\.com\/purlis\/purlis\/\.github\/workflows\/runner-image-base\.yml@refs\/heads\/main --deny-self-hosted-runners$/);
});

test("the job's token reaches gh's check of the pin, and nothing else the step runs", () => {
  assert.deepEqual(certificatesStep("false").sawToken, ["gh"]);
});

test("operator-image.yml builds on the certificates its step names, once they are settled", () => {
  const image = jobLines(read(".github/workflows/operator-image.yml")).get("image");
  const text = image.join("\n");
  const settled = text.indexOf(`name: ${STEP}`);
  const build = text.indexOf("name: Build the operator's image into a file");
  assert.ok(settled > 0 && settled < build, "the certificates are not settled before the build");
  assert.ok(text.includes("build-args: ${{ steps.certificates.outputs.args }}"));
  assert.ok(image.includes("      attestations: read"), "the image job cannot read the base's attestation");
  // A pull request that moves the pin builds the operator's image on it.
  assert.match(read(".github/workflows/operator-image.yml"), /^ {6}- runner-image\/base\.json$/m);
  assert.match(read(".github/workflows/operator-image.yml"), /^ {6}- tools\/fixture-images\*$/m);
});

/**
 * The `env:` of the step named `name` in `job`'s lines, each `${{ steps.<id>.outputs.<key> }}`
 * read from `outputs[id][key]`, and any other expression left as its own text, standing in for
 * the value the runner would give it.
 */
function stepEnv(body, name, outputs = {}) {
  const at = body.findIndex((l) => l.trim() === `- name: ${name}`);
  assert.ok(at >= 0, `no step named ${name}`);
  const stepIndent = body[at].search(/\S/);
  const env = {};
  let inEnv = -1;
  for (const line of body.slice(at + 1)) {
    if (line.trim() === "") continue;
    const indent = line.search(/\S/);
    if (indent <= stepIndent) break;
    if (line.trim() === "env:") { inEnv = indent; continue; }
    if (inEnv >= 0 && indent > inEnv) {
      const m = /^\s*(\w+): (.*)$/.exec(line);
      if (m) env[m[1]] = m[2].replace(/\$\{\{\s*steps\.(\w+)\.outputs\.(\w+)\s*\}\}|\$\{\{[^}]*\}\}/g, (expr, id, key) => (id ? outputs[id]?.[key] ?? "" : expr));
    } else inEnv = -1;
  }
  return env;
}

const SBOM_STEP = "This architecture's SBOM names the operator's binary and its packages";

/**
 * Runs operator-image.yml's SBOM step on an image whose SBOM lists `purls`, with the outputs the
 * certificates step gave: `{ status, out }`. syft and its download are stand-ins.
 */
function sbomStep(purls, outputs) {
  const body = jobLines(read(".github/workflows/operator-image.yml")).get("image");
  const dir = mkdtempSync(join(tmpdir(), "operator-image-sbom-"));
  const bin = join(dir, "bin");
  mkdirSync(bin);
  const sbom = JSON.stringify({ components: purls.map((purl) => ({ purl })) });
  writeFileSync(join(dir, "syft"), `#!/bin/sh\necho '${sbom}'\n`);
  writeFileSync(join(bin, "curl"), "#!/bin/sh\nwhile [ $# -gt 0 ]; do [ \"$1\" = -o ] && : > \"$2\"; shift; done\n");
  // Reads its input to the end, as the real one does. One that ends first can stop the step's
  // `echo` with SIGPIPE, and under `pipefail` the step then fails with 141 (#10881).
  writeFileSync(join(bin, "sha256sum"), "#!/bin/sh\ncat > /dev/null\n");
  writeFileSync(join(bin, "tar"), "#!/bin/sh\n");
  for (const p of [join(dir, "syft"), join(bin, "curl"), join(bin, "sha256sum"), join(bin, "tar")]) chmodSync(p, 0o755);
  const run = spawnSync("bash", ["-c", stepScript(body, SBOM_STEP)], {
    env: { ...stepEnv(body, SBOM_STEP, { certificates: outputs }), PATH: `${bin}:${process.env.PATH}`, RUNNER_TEMP: dir, ARCH: "amd64" },
    encoding: "utf8",
  });
  return { status: run.status, out: run.stdout + run.stderr };
}

// What syft lists of an image whose CA bundle was copied in: Ubuntu's own packages, and no
// `ca-certificates`, since dpkg never installed it there.
const PINNED_SBOM = ["pkg:cargo/purlis-cluster-operator@0.1.0", "pkg:deb/ubuntu/libc6@2.42-0ubuntu1?arch=amd64"];

test("a pull request's pinned build is not asked for the ca-certificates package it copied no entry of", () => {
  const { outputs } = certificatesStep("false");
  const { status, out } = sbomStep(PINNED_SBOM, outputs);
  assert.equal(status, 0, out);
});

test("a build from the archive still has to list the ca-certificates package in its SBOM", () => {
  const { status, out } = sbomStep(PINNED_SBOM, { certificates: "archive" });
  assert.notEqual(status, 0, out);
  assert.match(out, /^::error::the SBOM has no pkg:deb\/ubuntu\/ca-certificates@ component$/m);
  const listed = sbomStep([...PINNED_SBOM, "pkg:deb/ubuntu/ca-certificates@20250419?arch=all"], { certificates: "archive" });
  assert.equal(listed.status, 0, listed.out);
});
