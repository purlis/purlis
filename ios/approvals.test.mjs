// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **No path of the app asks iOS for an unlock that takes the passcode** (ADR 0136 as amended
 * 2026-12-26). A simulator has no enrolled face to show it with, so this reads the app's Swift as
 * text; a run on a real iPhone (`README.md`) shows the prompt.
 */
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import test from "node:test";

const app = new URL("App/", import.meta.url);
const swift = readdirSync(app)
  .filter((name) => name.endsWith(".swift"))
  .map((name) => readFileSync(new URL(name, app), "utf8").replace(/^\s*\/\/.*$/gm, ""))
  .join("\n");

test("the person is asked in one place, for Face ID or Touch ID alone", () => {
  const asks = [...swift.matchAll(/\.evaluatePolicy\(\s*\.(\w+)/g)].map(([, policy]) => policy);
  assert.deepEqual(asks, ["deviceOwnerAuthenticationWithBiometrics"]);
  assert.match(swift, /localizedFallbackTitle = ""/);
});

test("what the prompt gave asks for nothing more when a key signs with it", () => {
  assert.match(swift, /interactionNotAllowed = true/);
});

test("no key is made that the passcode opens", () => {
  assert.doesNotMatch(swift, /\.userPresence|\.devicePasscode|\.biometryAny/);
  assert.match(swift, /\[\.privateKeyUsage, \.biometryCurrentSet\]/);
});
