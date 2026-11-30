// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { STEP_NAMES } from "../bindings";
import { stepSaid } from "./stepWords";

describe("a step in words", () => {
  it("says every step the contract names, in plain words with the pool's name", () => {
    // The contract's names, as the app exports them from `steps.rs` (`Name::ALL`).
    for (const step of STEP_NAMES) {
      const said = stepSaid(step, "lab");
      expect(said, step).not.toBe(step);
      expect(said, step).not.toMatch(/_|\{pool\}/);
    }
    expect(stepSaid("runner_start", "lab")).toBe("Starting the runner on lab");
  });

  it("shows a step this window has no words for as it is, never a guess", () => {
    expect(stepSaid("a_step_from_a_newer_purlis", "lab")).toBe("a_step_from_a_newer_purlis");
  });
});
