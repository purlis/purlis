// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

// The census's REST operations come only from the tarball the TSV pins (#8854's review). Run with
// `node --test tools/`.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { gzipSync } from "node:zlib";

import { operations, pinned } from "./forge-census-rest-operations.mjs";

/** A gzipped ustar of `files`, as `npm pack` writes one. */
function tgz(files) {
  const blocks = [];
  for (const [name, text] of Object.entries(files)) {
    const body = Buffer.from(text);
    const header = Buffer.alloc(512);
    header.write(name, 0);
    header.write("0000644\0", 100);
    header.write(`${body.length.toString(8).padStart(11, "0")}\0`, 124);
    header.write("0", 156);
    header.write("ustar\0" + "00", 257);
    header.fill(" ", 148, 156);
    let sum = 0;
    for (const byte of header) sum += byte;
    header.write(`${sum.toString(8).padStart(6, "0")}\0 `, 148);
    blocks.push(header, body, Buffer.alloc((512 - (body.length % 512)) % 512));
  }
  blocks.push(Buffer.alloc(1024));
  return gzipSync(Buffer.concat(blocks));
}

const PACKAGE = tgz({
  "package/package.json": JSON.stringify({ name: "@octokit/openapi", version: "9.9.9" }),
  "package/generated/api.github.com.json": JSON.stringify({
    paths: {
      "/repos/{owner}/{repo}/pulls": {
        post: { operationId: "pulls/create" },
        get: { operationId: "pulls/list" },
      },
      "/user": { get: { operationId: "users/get-authenticated" } },
    },
  }),
});
const SHA = createHash("sha256").update(PACKAGE).digest("hex");

test("a tarball that hashes to the pin is written as its repo operations, its hash in the header", () => {
  const tsv = operations(PACKAGE, SHA);
  assert.match(tsv, new RegExp(`@octokit/openapi@9\\.9\\.9 .*\\(tarball sha256 ${SHA}\\)`));
  assert.deepEqual(
    tsv.split("\n").filter((l) => l && !l.startsWith("#")),
    ["GET\t/repos/{owner}/{repo}/pulls\tpulls/list", "POST\t/repos/{owner}/{repo}/pulls\tpulls/create"],
  );
  assert.equal(pinned(tsv), SHA);
});

test("a tarball that does not hash to the pin is refused", () => {
  assert.throws(() => operations(PACKAGE, "0".repeat(64)), /not the pinned 0{64}/);
});

test("the vendored TSV pins @octokit/openapi 24.0.0's tarball", () => {
  const tsv = readFileSync(
    new URL("../crates/purlis-core/tests/fixtures/forge-census/github-rest-operations.tsv", import.meta.url),
    "utf8",
  );
  assert.equal(pinned(tsv), "947ca03fcac48ad091aced18dae7a94ad1a75ebcdfa5d6f82dd80b3711e37c8a");
});
