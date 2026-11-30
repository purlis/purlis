// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { stepSaid } from "./stepWords";

/** Every step the contract names, as `steps.rs`'s `Name::as_str` says each. */
const contract = (() => {
  const source = readFileSync(
    resolve(__dirname, "../../../crates/session-protocol/src/steps.rs"),
    "utf8",
  );
  const body = (source.split("pub const fn as_str(self) -> &'static str {")[1] ?? "").split(
    "\n    }\n",
  )[0];
  return [...(body ?? "").matchAll(/Name::\w+ => "([a-z_]+)"/g)].map((m) => m[1] ?? "");
})();

describe("a step in words", () => {
  it("says every step the contract names, in plain words with the pool's name", () => {
    expect(contract.length).toBeGreaterThan(20);
    for (const step of contract) {
      const said = stepSaid(step, "lab");
      expect(said, step).not.toBe(stepSaid("an_unknown_step", "lab"));
      expect(said, step).not.toMatch(/_|\{pool\}/);
    }
    expect(stepSaid("runner_start", "lab")).toBe("Starting the runner on lab");
  });

  it("says a step this window does not know without its contract name", () => {
    expect(stepSaid("a_step_from_a_newer_purlis", "lab")).toBe("Working on lab");
  });
});
