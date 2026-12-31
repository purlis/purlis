// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { STEP_NAMES } from "../bindings";
import type { SentSoFar } from "../bindings";
import { givesUpSaid, paceSaid, sentSaid, stepSaid } from "./stepWords";

/** `mib` of `of_mib` gone, `of_kib` in all, at no rate known yet. */
function sent(mib: number, of_mib: number, of_kib = of_mib * 1024): SentSoFar {
  return { mib, of_mib, of_kib, all: false, kib_per_second: null, needs_secs: null };
}

describe("a step in words", () => {
  it("says every step the contract names, in plain words with the pool's name", () => {
    // The contract's names, as the app exports them from `steps.rs` (`Name::ALL`).
    for (const step of STEP_NAMES) {
      const said = stepSaid(step, "lab");
      expect(said, step).not.toBe(step);
      expect(said, step).not.toMatch(/_|\{pool\}/);
    }
    expect(stepSaid("runner_start", "lab")).toBe("Starting the runner on lab");
    expect(stepSaid("code_wait", "lab")).toBe("Waiting for another chat to send the code to lab");
  });

  it("shows a step this window has no words for as it is, never a guess", () => {
    expect(stepSaid("a_step_from_a_newer_purlis", "lab")).toBe("a_step_from_a_newer_purlis");
  });

  it("says how much of a large send has gone, and that the runner takes it in once all has (#3070)", () => {
    expect(sentSaid(sent(120, 412))).toBe("120 of 412 MiB");
    expect(sentSaid({ ...sent(412, 412), all: true })).toBe(
      "412 MiB sent, the runner is taking it in",
    );
    // Its MiB are rounded, so only the bytes say it has all gone.
    expect(sentSaid(sent(412, 413))).toBe("412 of 413 MiB");
    expect(sentSaid(sent(1, 2))).toBe("1 of 2 MiB");
    // A send of a MiB or less says nothing: it is over before anyone reads it.
    expect(sentSaid(sent(0, 1))).toBeUndefined();
    // Its bytes say whether it is large enough, never its rounded-up MiB (#9928): 1.1 MiB is said
    // as 2, and says nothing, as the chat that asked is told its stage alone.
    expect(sentSaid(sent(0, 2, 1_126))).toBeUndefined();
    expect(sentSaid(sent(1, 2, 2_047))).toBeUndefined();
    expect(sentSaid(null)).toBeUndefined();
  });

  it("says a send's rate and the time it needs yet, once they are known (#9928)", () => {
    const going = { ...sent(120, 412), kib_per_second: 2048, needs_secs: 146 };
    expect(sentSaid(going)).toBe("120 of 412 MiB at 2.0 MiB/s, about 2 min 26 s to go");
    expect(sentSaid({ ...going, kib_per_second: 512, needs_secs: 3_900 })).toBe(
      "120 of 412 MiB at 512 KiB/s, about 1 h 5 min to go",
    );
    // All gone: the runner takes it in, whatever its rate was.
    expect(sentSaid({ ...going, mib: 412, all: true })).toBe(
      "412 MiB sent, the runner is taking it in",
    );
    // Its pace alone, beside a bar that says the MiB: once known, and never once all is gone.
    expect(paceSaid(going)).toBe("at 2.0 MiB/s, about 2 min 26 s to go");
    expect(paceSaid(sent(120, 412))).toBeUndefined();
    expect(paceSaid({ ...going, mib: 412, all: true })).toBeUndefined();
  });

  it("says when a step's wait gives up, and nothing where it has none (#9928)", () => {
    expect(givesUpSaid(540)).toBe("gives up in 9 min");
    expect(givesUpSaid(45)).toBe("gives up in 45 s");
    expect(givesUpSaid(null)).toBeUndefined();
  });
});
