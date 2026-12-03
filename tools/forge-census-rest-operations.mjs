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
//   npm pack @octokit/openapi@<version>
//   shasum -a 256 octokit-openapi-<version>.tgz
//   tar -xzf octokit-openapi-<version>.tgz
//   node tools/forge-census-rest-operations.mjs package/generated/api.github.com.json \
//     <version> <sha256 of the tarball> > crates/purlis-core/tests/fixtures/forge-census/github-rest-operations.tsv
//
// Then bless the census (`FORGE_CENSUS_BLESS=1`, see the fixture folder's README) and
// read its diff.

import { readFileSync } from "node:fs";

const [file, version, sha256] = process.argv.slice(2);
if (!file || !version || !/^[0-9a-f]{64}$/.test(sha256 ?? "")) {
  console.error(
    "usage: forge-census-rest-operations.mjs <api.github.com.json> <package version> <tarball sha256>",
  );
  process.exit(2);
}

const description = JSON.parse(readFileSync(file, "utf8"));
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
process.stdout.write(out.join("\n") + "\n");
