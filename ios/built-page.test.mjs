// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** **The page as it was built** (`dist/web`): `test.sh` runs this once `build.sh` has made it. */
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import test from "node:test";

const assets = new URL(process.env.PAGE_ASSETS ?? "dist/web/assets/", import.meta.url);

test("what is for a screen reader alone is hidden: the window's `sr-only` is in the page", () => {
  const css = readdirSync(assets)
    .filter((name) => name.endsWith(".css"))
    .map((name) => readFileSync(new URL(name, assets), "utf8"))
    .join("");
  const [, rule] = /\.sr-only\{([^}]*)\}/.exec(css) ?? [];
  assert.ok(rule, "the built stylesheet has no sr-only");
  assert.match(rule, /position:absolute/);
  assert.match(rule, /width:1px/);
  assert.match(rule, /overflow:hidden/);
});
