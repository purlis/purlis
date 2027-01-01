#!/usr/bin/env node
// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **The cluster operator's image a release is compiled with** (`release.yml`'s `operator-image`).
//
//   node tools/operator-image-for-release.mjs SHA [MINUTES]
//
// Prints `ghcr.io/<owner>/purlis-cluster-operator@sha256:…`: the image of the newest commit, from
// SHA back, that has one, was published by `operator-image.yml` from that commit, and holds the
// same operator files as SHA. Most commits publish none, so it is usually an earlier one's. The
// app carries SHA's install files, so an image of other operator files never fits. Where SHA's own
// operator run is still going, it asks again for up to MINUTES (0 unless given). Exits 1, and says
// why, where nothing fits, and at once where GitHub or the registry doesn't answer: an error is never
// taken for "no image", and a guess never names one.
//
// Needs IMAGE, GITHUB_REPOSITORY and GH_TOKEN, and no history: GitHub says which commits those are.
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

/** What the image and the install files are made from. */
export const OPERATOR_FILES = ["operator", "crates/cluster-doctor", "rust-toolchain.toml"];

const MOST_COMMITS = 2000;

/**
 * The commits from `sha` back whose operator files are `sha`'s, newest first: up to and with the
 * last that changed one. `api(path)` answers GitHub's JSON. Throws where that one isn't among the
 * last MOST_COMMITS.
 */
export function commitsThatFit({ repo, sha, api }) {
  const changed = OPERATOR_FILES.map((file) => api(`repos/${repo}/commits?sha=${sha}&path=${file}&per_page=1`)[0]?.sha);
  if (changed.some((commit) => !commit)) throw new Error(`GitHub names no commit for one of ${OPERATOR_FILES.join(", ")}`);
  const fit = [];
  for (let page = 1; fit.length < MOST_COMMITS; page += 1) {
    const listed = api(`repos/${repo}/commits?sha=${sha}&per_page=100&page=${page}`);
    for (const { sha: commit } of listed) {
      fit.push(commit);
      if (changed.includes(commit)) return fit;
    }
    if (listed.length === 0) break;
  }
  throw new Error(`the last change of the operator's files isn't among the ${fit.length} commits before ${sha}`);
}

/**
 * The newest of `commits` (newest first) with a published image: `{ commit, digest }`, or `null`.
 * `digestOf(commit)` (`null` where there is no image) and `published(commit, digest)` answer or
 * throw.
 */
export async function newestPublished({ commits, digestOf, published }) {
  for (const commit of commits) {
    const digest = await digestOf(commit);
    if (digest !== null && published(commit, digest)) return { commit, digest };
  }
  return null;
}

/** A token to pull `repository` with, for a puller who has not signed in. */
export async function pullToken({ repository, get = fetch }) {
  const asked = await get(`https://ghcr.io/token?scope=repository:${repository}:pull`);
  if (asked.status !== 200) throw new Error(`the registry's token endpoint answered ${asked.status}`);
  return (await asked.json()).token;
}

/** The digest `tag` of `repository` names, or `null` where there is no such tag. */
export async function digestOfTag({ repository, tag, token, get = fetch }) {
  const answer = await get(`https://ghcr.io/v2/${repository}/manifests/${tag}`, {
    method: "HEAD",
    headers: { Authorization: `Bearer ${token}`, Accept: "application/vnd.oci.image.index.v1+json" },
  });
  if (answer.status === 404) return null;
  const digest = answer.headers.get("docker-content-digest");
  if (answer.status !== 200 || !/^sha256:[0-9a-f]{64}$/.test(digest ?? "")) {
    throw new Error(`the registry answered ${answer.status} for ${tag}, with ${digest ?? "no digest"}`);
  }
  return digest;
}

/**
 * Whether `image@digest` was published by `operator-image.yml` on main from `commit`. `false` only
 * for a real mismatch: GitHub keeps no attestation of it, or one that verifies as this repository's
 * and not as that workflow's from that commit. `gh(args)` answers or throws; where it throws for any
 * other reason, so does this.
 */
export function provenanceHolds({ image, repo, commit, digest, gh }) {
  try {
    if (JSON.parse(gh(["api", `repos/${repo}/attestations/${digest}`])).attestations.length === 0) return false;
  } catch (why) {
    if (/\(HTTP 404\)/.test(String(why.stderr))) return false;
    throw why;
  }
  const verify = (...more) => gh(["attestation", "verify", `oci://${image}@${digest}`, "--repo", repo, ...more]);
  const strict = [
    "--cert-identity", `https://github.com/${repo}/.github/workflows/operator-image.yml@refs/heads/main`,
    "--source-ref", "refs/heads/main", "--source-digest", commit, "--deny-self-hosted-runners",
  ];
  try {
    verify(...strict);
    return true;
  } catch {
    // gh ends the same way for a mismatch and for a network that failed. What tells them apart: the
    // looser question is answered now, and the strict one, asked again, still isn't.
    verify();
  }
  try {
    verify(...strict);
    return true;
  } catch {
    return false;
  }
}

const here = fileURLToPath(import.meta.url);
if (process.argv[1] === here) {
  const [sha, minutes = "0"] = process.argv.slice(2);
  const { IMAGE: image, GITHUB_REPOSITORY: repo } = process.env;
  if (!/^[0-9a-f]{40}$/.test(sha ?? "") || !/^\d+$/.test(minutes) || !image?.startsWith("ghcr.io/") || !repo) {
    console.error("usage: IMAGE=ghcr.io/… GITHUB_REPOSITORY=… operator-image-for-release.mjs SHA [MINUTES]");
    process.exit(2);
  }
  const gh = (args) => execFileSync("gh", args, { encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "pipe"] });
  const api = (path) => JSON.parse(gh(["api", path]));
  const published = (commit, digest) => {
    const holds = provenanceHolds({ image, repo, commit, digest, gh });
    if (!holds) console.error(`the image of ${commit} is passed over: its provenance isn't operator-image.yml's from that commit`);
    return holds;
  };
  const repository = image.slice("ghcr.io/".length);
  const look = async (commits) => {
    // Once for each look: a token doesn't last as long as the wait.
    const token = await pullToken({ repository });
    return newestPublished({
      commits,
      digestOf: (commit) => digestOfTag({ repository, tag: `sha-${commit}`, token }),
      published,
    });
  };
  const until = Date.now() + Number(minutes) * 60_000;
  try {
    const commits = commitsThatFit({ repo, sha, api });
    let found = await look(commits);
    while (found === null && Date.now() < until) {
      console.error("no published image fits yet: asking again in a minute");
      await new Promise((resolve) => setTimeout(resolve, 60_000));
      found = await look(commits);
    }
    if (found === null) {
      throw new Error(`no published image holds ${sha}'s operator files, which ${commits.at(-1)} changed last. Its "cluster operator" run on main publishes one: see how that run ended`);
    }
    console.error(`the image of ${found.commit}`);
    console.log(`${image}@${found.digest}`);
  } catch (why) {
    console.error(`no operator image: ${why.message}\n${why.stderr ?? ""}`.trim());
    process.exit(1);
  }
}
