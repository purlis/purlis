#!/usr/bin/env node
// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// **The REST operations the forge census runs** (#8827, spec #8825 §6.5): every method and path
// under `/repos/{owner}/{repo}` in GitHub's published REST description, written as the TSV
// `crates/purlis-core/tests/fixtures/forge-census/github-rest-operations.tsv` reads.
//
// The description is `generated/api.github.com.json` of the npm package `@octokit/openapi`
// (MIT; GitHub's `github/rest-api-description`, also MIT, with Octokit's extension). Only the
// method, the path and the operation id are kept: the 13 MB description is not vendored.
//
// It reads the package's tarball itself, offline, and hashes it: the tarball's sha256 must be the
// one the TSV's header pins, or nothing is written. Moving to a newer package is a decision of its
// own: name the new tarball's sha256 with `--pin`, and the tarball must still hash to it.
//
//   npm pack @octokit/openapi@<version>
//   node tools/forge-census-rest-operations.mjs octokit-openapi-<version>.tgz [--pin <sha256>] \
//     > crates/purlis-core/tests/fixtures/forge-census/github-rest-operations.tsv.new
//   mv crates/purlis-core/tests/fixtures/forge-census/github-rest-operations.tsv{.new,}
//
// (Write to a new file first: the TSV the pin is read from is the one being replaced.) Then bless
// the census (`FORGE_CENSUS_BLESS=1`, see the fixture folder's README) and read its diff.

import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { gunzipSync } from "node:zlib";

const TSV = fileURLToPath(
  new URL(
    "../crates/purlis-core/tests/fixtures/forge-census/github-rest-operations.tsv",
    import.meta.url,
  ),
);
const DESCRIPTION = "package/generated/api.github.com.json";

/** The tarball sha256 a TSV's header pins. */
export function pinned(tsv) {
  const pin = /\(tarball sha256 ([0-9a-f]{64})\)/.exec(tsv);
  if (!pin) throw new Error("the TSV's header pins no tarball sha256");
  return pin[1];
}

/** Every regular file of a gzipped tar (npm's ustar), by path. */
export function untar(tgz) {
  const tar = gunzipSync(tgz);
  const files = new Map();
  const text = (at, len) => tar.toString("utf8", at, at + len).replace(/\0.*$/s, "");
  for (let at = 0; at + 512 <= tar.length; ) {
    const name = text(at, 100);
    if (!name) break;
    const size = parseInt(text(at + 124, 12).trim() || "0", 8);
    const type = text(at + 156, 1);
    const prefix = text(at + 257, 6).startsWith("ustar") ? text(at + 345, 155) : "";
    const path = prefix ? `${prefix}/${name}` : name;
    if (type === "0" || type === "") files.set(path, tar.subarray(at + 512, at + 512 + size));
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return files;
}

/** The TSV of `tgz`'s operations, or an error when the tarball does not hash to `pin`. */
export function operations(tgz, pin) {
  const sha256 = createHash("sha256").update(tgz).digest("hex");
  if (sha256 !== pin) {
    throw new Error(
      `the tarball's sha256 is ${sha256}, not the pinned ${pin}: ` +
        "check where it came from, and pass --pin <sha256> only to move to a newer package on purpose",
    );
  }
  const files = untar(tgz);
  const { version } = JSON.parse(files.get("package/package.json")?.toString("utf8") ?? "{}");
  const json = files.get(DESCRIPTION);
  if (!version || !json) throw new Error(`the tarball has no package.json version or ${DESCRIPTION}`);
  const description = JSON.parse(json.toString("utf8"));

  const methods = ["get", "head", "post", "put", "patch", "delete"];
  const rows = [];
  for (const [path, item] of Object.entries(description.paths)) {
    if (!path.startsWith("/repos/{owner}/{repo}")) continue;
    for (const method of methods) {
      const op = item[method];
      if (op) rows.push([method.toUpperCase(), path, op.operationId ?? ""]);
    }
  }
  const rank = (row) => methods.indexOf(row[0].toLowerCase());
  rows.sort((a, b) => (a[1] < b[1] ? -1 : a[1] > b[1] ? 1 : rank(a) - rank(b)));

  const out = [
    `# GitHub's REST description, every operation under /repos/{owner}/{repo}: method, path, operationId.`,
    `# From npm @octokit/openapi@${version} generated/api.github.com.json (tarball sha256 ${sha256}),`,
    `# which is GitHub's github/rest-api-description with Octokit's extension. MIT License,`,
    `# Copyright (c) 2020 Octokit contributors; the description itself says "license: MIT".`,
    `# Written by tools/forge-census-rest-operations.mjs; never edit by hand.`,
    ...rows.map((r) => r.join("\t")),
  ];
  return out.join("\n") + "\n";
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const at = args.indexOf("--pin");
  const pin = at >= 0 ? args.splice(at, 2)[1] : undefined;
  const [tarball] = args;
  if (!tarball || args.length !== 1 || (at >= 0 && !/^[0-9a-f]{64}$/.test(pin ?? ""))) {
    console.error("usage: forge-census-rest-operations.mjs <octokit-openapi-<version>.tgz> [--pin <sha256>]");
    process.exit(2);
  }
  try {
    process.stdout.write(operations(readFileSync(tarball), pin ?? pinned(readFileSync(TSV, "utf8"))));
  } catch (e) {
    console.error(`forge-census-rest-operations: ${e.message}`);
    process.exit(1);
  }
}
