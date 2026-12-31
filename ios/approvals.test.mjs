// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Every path of the app asks iOS for Face ID or Touch ID** (ADR 0136 as amended 2026-12-26). A
 * simulator has no enrolled face to show it with, so this reads the app's Swift as text; a run on a
 * real iPhone (`README.md`) shows the prompt.
 */
import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import test from "node:test";
import { endedSaid } from "./web/pairingWords.ts";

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

test("every key that approves is made for Face ID or Touch ID", () => {
  assert.doesNotMatch(swift, /\.userPresence|\.devicePasscode|\.biometryAny/);
  assert.match(swift, /\[\.privateKeyUsage, \.biometryCurrentSet\]/);
});

test("a pairing that Face ID or Touch ID ended says why in a line of its own", () => {
  const whys = [
    "unlock_cancelled",
    "unlock_locked",
    "unlock_not_set_up",
    "unlock_off",
    "unlock_none_here",
    "unlock_unavailable",
  ];
  const lines = whys.map((why) => endedSaid(why, undefined, false));
  for (const [at, line] of lines.entries()) assert.ok(line, `${whys[at]} has no words`);
  assert.equal(new Set(lines).size, whys.length);
  const vague = whys.filter((_, at) => lines[at].includes("can't be used right now"));
  assert.deepEqual(vague, ["unlock_unavailable"]);
});
