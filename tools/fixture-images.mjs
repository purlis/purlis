#!/usr/bin/env node
// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **The remote parity job's other machines, pulled by digest** (#7983). The images of the sshd,
// rootless Podman's sshd, the machine without Docker and the machine that boots systemd are
// built once, from main, by `.github/workflows/parity-fixture-images.yml`, pushed to the
// organisation's registry, and pinned by digest in `tests/parity/fixture-images.json` beside the
// source they were built from: their Dockerfile, the files it copies and its build arguments. So
// a run of `remote-parity` pulls them and never asks Alpine's CDN or Ubuntu's mirror for a
// package. A fixture whose files a change has moved past its pin, or one not pinned yet, is built
// here instead, as before, and says so.
//
//   node tools/fixture-images.mjs prepare-all
//       Each fixture's image, tagged with its name for its `up.sh`: pulled by digest when its pin
//       is current, built here otherwise (three tries either way), and built here with this
//       account's uid where its `POOL_UID` is another. A fixture that cannot be had is one
//       `::error::` line naming it and its image, and the command exits 1 once every fixture was
//       tried.
//   node tools/fixture-images.mjs stale
//       The fixtures whose pin is missing or behind their files, as a JSON list (the publish's
//       matrix).
//   node tools/fixture-images.mjs stage NAME DIR
//       NAME's Dockerfile and the files it copies, and nothing else, into DIR: the build context.
//   node tools/fixture-images.mjs build-args NAME
//       NAME's build arguments, one `KEY=VALUE` a line.
//   node tools/fixture-images.mjs pin NAME REF
//       Writes REF (`<image>@sha256:<digest>`) as NAME's pin, with the source it was built from.
//   node tools/fixture-images.mjs from NAME [--pull]
//       The image NAME's stage is built on (#8248): its pin when current, pulled by digest first
//       with `--pull` (three tries), and otherwise the name of its stage, so a build handed it as
//       `BASE` builds the base in the job, and a `::warning` says why.
//   node tools/fixture-images.mjs cause LOG
//       The one cause a failed build's LOG gives, when Ubuntu's archive or another package mirror
//       did not answer: a `::error` line, and exit 0; nothing, and exit 1, otherwise.
//
// `--manifest PATH`, before the command, reads another manifest of the same shape: the runner
// image's base is `runner-image/base.json`, built and pinned by `runner-image-base.yml`.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { fileURLToPath } from "node:url";

export const MANIFEST = "tests/parity/fixture-images.json";
const ROOT = fileURLToPath(new URL("../", import.meta.url));
const repoRead = (path) => readFileSync(join(ROOT, path), "utf8");

/** The manifest at `path`, read through `readFile` (a repository path to its text). */
export function loadManifest(readFile = repoRead, path = MANIFEST) {
  return JSON.parse(readFile(path));
}

/**
 * The text of `dockerfile` through stage `target`: every line before the first `FROM` that comes
 * after the target's own, so the stages it is built on and the global `ARG`s are in it, and the
 * stages built on it are not. All of it when there is no target.
 */
export function throughStage(dockerfile, target) {
  if (!target) return dockerfile;
  const lines = dockerfile.split("\n");
  const at = lines.findIndex((l) => new RegExp(`^FROM\\s.*\\sAS\\s+${target}\\s*$`, "i").test(l));
  if (at < 0) throw new Error(`no stage ${target} in the Dockerfile`);
  const next = lines.findIndex((l, i) => i > at && /^FROM\s/i.test(l));
  return lines.slice(0, next < 0 ? lines.length : next).join("\n");
}

/** The sources a Dockerfile's `COPY` lines name (never their destination). */
export function copiedSources(dockerfile) {
  const out = [];
  for (const line of dockerfile.split("\n")) {
    const m = /^\s*COPY\s+(.*)$/i.exec(line);
    if (!m) continue;
    const words = m[1].trim().split(/\s+/).filter((w) => !w.startsWith("--"));
    out.push(...words.slice(0, -1));
  }
  return out;
}

/**
 * What a fixture's image is built from, as one digest: its Dockerfile, each file it copies (by
 * name and text) and its build arguments. The image's pin is current only while this is the
 * source the pin names.
 */
export function sourceOf(fixture, readFile = repoRead) {
  const hash = createHash("sha256");
  const part = (label, text) => hash.update(`${label}\0${text.length}\0${text}\0`);
  part("dockerfile", throughStage(readFile(fixture.dockerfile), fixture.target));
  if (fixture.target) part("target", fixture.target);
  for (const file of [...fixture.files].sort()) part(`file:${file}`, readFile(`${fixture.context}/${file}`));
  const args = Object.entries(fixture.buildArgs ?? {}).sort(([a], [b]) => a.localeCompare(b));
  part("build-args", JSON.stringify(args));
  return `sha256:${hash.digest("hex")}`;
}

/**
 * Why `ref` cannot be fixture `name`'s pin, or `null` when it can: a pin names its image by
 * digest alone, and the image is `name`'s own package (its `package`, or
 * `<registry>/<owner>/purlis-parity-<name>`), so a pin can never point one image at another's.
 */
export function pinRefusal(name, ref, fixture = {}) {
  const own = fixture.package ?? `purlis-parity-${name}`;
  const m = /^([a-z0-9.-]+\/[a-z0-9-]+)\/([a-z0-9-]+)@sha256:[0-9a-f]{64}$/.exec(ref ?? "");
  if (!m) return "names no image by digest; a fixture is pinned by digest alone";
  if (m[2] !== own) return `names ${m[2]}, and ${m[2]} is not ${name}'s package (${own})`;
  return null;
}

/**
 * The manifest (read from `path`) with `ref` as `name`'s pin. Throws for a ref `pinRefusal`
 * refuses.
 */
export function withPin(manifest, name, ref, readFile = repoRead, path = MANIFEST) {
  const fixture = manifest.fixtures[name];
  if (!fixture) throw new Error(`no fixture ${name} in ${path}`);
  const refused = pinRefusal(name, ref, fixture);
  if (refused) throw new Error(`${ref} ${refused}`);
  const image = { ref, source: sourceOf(fixture, readFile) };
  return { ...manifest, fixtures: { ...manifest.fixtures, [name]: { ...fixture, image } } };
}

/** Whether a fixture's pin is there and current: `current`, `stale` or `unpinned`. */
export function pinState(fixture, readFile = repoRead) {
  if (!fixture.image) return "unpinned";
  return fixture.image.source === sourceOf(fixture, readFile) ? "current" : "stale";
}

/** Copies a fixture's Dockerfile and the files it copies into `dir`. */
function stageFiles(fixture, dir, readFile = repoRead) {
  mkdirSync(dir, { recursive: true });
  writeFileSync(join(dir, basename(fixture.dockerfile)), readFile(fixture.dockerfile));
  for (const file of fixture.files) {
    // Its mode as committed: an entrypoint stays executable.
    const from = join(ROOT, fixture.context, file);
    writeFileSync(join(dir, file), readFileSync(from), { mode: statSync(from).mode & 0o777 });
  }
}

/** Pulls `ref`, up to `tries` times; throws one message naming the image when it never pulls. */
function pullPinned({ name, ref, docker, tries, wait }) {
  let last;
  for (let attempt = 1; attempt <= tries; attempt += 1) {
    try {
      docker(["pull", ref]);
      return;
    } catch (error) {
      last = error;
      if (attempt < tries) wait(attempt * 10_000);
    }
  }
  throw new Error(`fixture image ${name} (${ref}) unavailable after ${tries} tries: ${said(last)}`);
}

/** Why a pin is not used: its files moved past it, or there is none. */
function whyBuilt(fixture, state) {
  return state === "stale" ? `${fixture.dockerfile} or what it copies changed since it was pinned` : "it is not pinned yet";
}

/**
 * The image stage `fixture.target` of its Dockerfile is had from, as the `BASE` a build of the
 * stages after it is handed (#8248): `{ base, how, notice }`. Its pin when current (`how`
 * `pinned`), pulled by digest first when `pull` is set, so a build on Docker's own builder finds
 * it; otherwise the target's own name (`how` `built`), so the build makes the base in the job,
 * from the archive, as before. Throws one message naming the image when a pin is refused or will
 * not pull.
 */
export function baseOf({ name, fixture, readFile = repoRead, docker, pull = false, tries = 3, wait = sleep }) {
  const state = pinState(fixture, readFile);
  if (state === "current") {
    const { ref } = fixture.image;
    const refused = pinRefusal(name, ref, fixture);
    if (refused) throw new Error(`fixture image ${name} (${ref}) ${refused}`);
    if (pull) pullPinned({ name, ref, docker, tries, wait });
    return { base: ref, how: "pinned", notice: `${name}: ${ref}, by digest` };
  }
  return {
    base: fixture.target,
    how: "built",
    notice: `${name}: built in this job from the ${fixture.target} stage of ${fixture.dockerfile}, because ${whyBuilt(fixture, state)}; its apt layer asks Ubuntu's archive`,
  };
}

/**
 * The one cause a failed build's output gives when a package mirror did not answer, or `null`
 * when the build failed on its own account. apt goes on past an index it could not fetch and
 * then cannot find a package, so the index's warning is the cause, not the package's error.
 */
export function archiveCause(output) {
  const text = String(output ?? "");
  if (!MIRROR_UNREACHED.test(text)) return null;
  const line = text.split("\n").find((l) => MIRROR_UNREACHED.test(l))?.trim() ?? "";
  return `the Ubuntu archive is unreachable (or another package mirror): the build's apt could not fetch from it, so this failure is not the change's. apt said: ${line}`;
}

const said = (error) => String(error?.stderr || error?.message || error).trim().split("\n").filter(Boolean).at(-1) ?? "no answer";
const sleep = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

/**
 * Makes fixture `name`'s image here, tagged `tag`: `{ how, notice }`, where `how` is `pulled` or
 * `built`. `docker(args)` runs docker and returns its output or throws. Throws one message naming
 * the fixture when its image cannot be pulled or built. A fixture whose build arguments give a
 * `POOL_UID` is built here with `uid` instead when the two differ: its `pool` must be this
 * account's to own rootless Podman's socket, and the pin's is a hosted runner's (#8009).
 */
export function prepare({
  name,
  fixture,
  tag,
  readFile = repoRead,
  docker,
  tries = 3,
  wait = sleep,
  contextDir,
  stage = (f, dir) => stageFiles(f, dir, readFile),
  uid,
}) {
  const pinned = fixture.buildArgs?.POOL_UID;
  const otherUid = pinned !== undefined && uid !== undefined && String(uid) !== pinned;
  const state = pinState(fixture, readFile);
  if (state === "current" && !otherUid) {
    const { ref } = fixture.image;
    // Checked here too, not only where a pin is written: a pin edited by hand is pulled here.
    const refused = pinRefusal(name, ref, fixture);
    if (refused) throw new Error(`fixture image ${name} (${ref}) ${refused}`);
    pullPinned({ name, ref, docker, tries, wait });
    docker(["tag", ref, tag]);
    return { how: "pulled", notice: `${name}: ${ref}, pulled by digest` };
  }
  const why = otherUid ? `this account's uid is ${uid}, and the pin's pool has ${pinned}` : whyBuilt(fixture, state);
  const buildArgs = otherUid ? { ...fixture.buildArgs, POOL_UID: String(uid) } : (fixture.buildArgs ?? {});
  const dir = contextDir ?? mkdtempSync(join(tmpdir(), `fixture-${name}-`));
  stage(fixture, dir);
  const args = Object.entries(buildArgs).flatMap(([k, v]) => ["--build-arg", `${k}=${v}`]);
  let last;
  for (let attempt = 1; attempt <= tries; attempt += 1) {
    try {
      docker(["build", "--file", join(dir, basename(fixture.dockerfile)), "--tag", tag, ...args, dir]);
      return { how: "built", notice: `${name}: built here from ${fixture.dockerfile}, because ${why}` };
    } catch (error) {
      last = error;
      if (attempt < tries) wait(attempt * 10_000);
    }
  }
  const cause = MIRROR_UNREACHED.test(String(last?.stderr || last?.message || last)) ? "; a package mirror could not be reached" : "";
  throw new Error(
    `fixture image ${name} could not be built from ${fixture.dockerfile} after ${tries} tries (built here because ${why}${cause}): ${said(last)}`,
  );
}

/**
 * What apk and apt print when a mirror did not answer, as against a build that failed on its own
 * account: only then does the error say a mirror is the cause.
 */
const MIRROR_UNREACHED =
  /fetch https?:\/\/\S+: (temporary error|network error|DNS lookup error|could not connect)|Failed to fetch https?:|Could not resolve|Temporary failure resolving|Connection (timed out|refused|reset|failed)|Unable to connect to|Some index files failed to download/i;

function realDocker(args) {
  return execFileSync("docker", args, { encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], maxBuffer: 64 * 1024 * 1024 });
}

function main(argv) {
  const [path, [command, ...rest]] = argv[0] === "--manifest" ? [argv[1], argv.slice(2)] : [MANIFEST, argv];
  const manifest = loadManifest(repoRead, path);
  const fixtureOf = (name) => {
    const fixture = manifest.fixtures[name];
    if (!fixture) throw new Error(`no fixture ${name} in ${path}`);
    return fixture;
  };
  if (command === "prepare-all" && rest.length === 0) {
    let failed = 0;
    for (const [name, fixture] of Object.entries(manifest.fixtures)) {
      try {
        const { how, notice } = prepare({ name, fixture, tag: name, docker: realDocker, uid: process.getuid?.() });
        console.log(how === "pulled" ? notice : `::warning title=Fixture image built here::${notice}`);
      } catch (error) {
        failed += 1;
        console.log(`::error title=Fixture image unavailable::${error.message}`);
      }
    }
    if (failed > 0) process.exit(1);
  } else if (command === "stale" && rest.length === 0) {
    console.log(JSON.stringify(Object.keys(manifest.fixtures).filter((n) => pinState(manifest.fixtures[n]) !== "current")));
  } else if (command === "stage" && rest.length === 2) {
    stageFiles(fixtureOf(rest[0]), rest[1]);
  } else if (command === "build-args" && rest.length === 1) {
    for (const [k, v] of Object.entries(fixtureOf(rest[0]).buildArgs ?? {})) console.log(`${k}=${v}`);
  } else if (command === "pin" && rest.length === 2) {
    const next = withPin(manifest, rest[0], rest[1], repoRead, path);
    writeFileSync(join(ROOT, path), `${JSON.stringify(next, null, 2)}\n`);
  } else if (command === "from" && (rest.length === 1 || (rest.length === 2 && rest[1] === "--pull"))) {
    const { base, how, notice } = baseOf({ name: rest[0], fixture: fixtureOf(rest[0]), docker: realDocker, pull: rest.length === 2 });
    // The notice on stderr, which the runner reads workflow commands from too; the base alone on
    // stdout, for `--build-arg BASE=$(…)`.
    console.error(how === "pinned" ? notice : `::warning title=The runner image's base built here::${notice}`);
    console.log(base);
  } else if (command === "cause" && rest.length === 1) {
    const cause = archiveCause(readFileSync(rest[0], "utf8"));
    if (!cause) process.exit(1);
    console.log(`::error title=The Ubuntu archive is unreachable::${cause}`);
  } else {
    throw new Error(
      "usage: fixture-images.mjs [--manifest PATH] prepare-all | stale | stage NAME DIR | build-args NAME | pin NAME REF | from NAME [--pull] | cause LOG",
    );
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  try {
    main(process.argv.slice(2));
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
