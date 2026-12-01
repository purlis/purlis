// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { STEP_NAMES } from "../bindings";
import { sentSaid, stepSaid } from "./stepWords";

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

  it("says how much of a large send has gone, and that the runner takes it in once all has (#3070)", () => {
    expect(sentSaid({ mib: 120, of_mib: 412, all: false })).toBe("120 of 412 MiB");
    expect(sentSaid({ mib: 412, of_mib: 412, all: true })).toBe(
      "412 MiB sent, the runner is taking it in",
    );
    // Its MiB are rounded, so only the bytes say it has all gone.
    expect(sentSaid({ mib: 412, of_mib: 413, all: false })).toBe("412 of 413 MiB");
    expect(sentSaid({ mib: 1, of_mib: 2, all: false })).toBe("1 of 2 MiB");
    // A send of a MiB or less says nothing: it is over before anyone reads it.
    expect(sentSaid({ mib: 0, of_mib: 1, all: false })).toBeUndefined();
    expect(sentSaid(null)).toBeUndefined();
  });
});
