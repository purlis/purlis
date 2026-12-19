// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { HELD_SAID, switchOf, WAKE_FIRST } from "./sandboxSwitch";

/** **Which way a chat's sandbox may be switched** (#7612), from what the core says of it. */
describe("which way a chat's sandbox may be switched", () => {
  const IN = { session: 7, why: "The project's own level.", unsandboxed: false, switch_held: null };

  it("is out of the sandbox for a chat in it, and into it for a chat without it", () => {
    expect(switchOf(IN, false)).toEqual({ to: "without" });
    expect(switchOf({ ...IN, unsandboxed: true }, false)).toEqual({ to: "in" });
  });

  it("is not offered for a chat the core said nothing of, or an older core's answer", () => {
    expect(switchOf(undefined, false)).toBeUndefined();
    expect(switchOf({ session: 7, why: "The project's own level." }, false)).toBeUndefined();
  });

  it("says what holds the chat where it is, and the way on", () => {
    expect(switchOf({ ...IN, switch_held: "policy" }, false)?.held).toBe(HELD_SAID.policy);
    expect(switchOf({ ...IN, switch_held: "pool" }, false)?.held).toBe(
      "A chat on a pool always runs sandboxed.",
    );
    expect(switchOf({ ...IN, unsandboxed: true, switch_held: "your_level" }, false)).toEqual({
      to: "in",
      held: HELD_SAID.your_level,
    });
    expect(switchOf({ ...IN, switch_held: "no_conversation" }, false)?.held).toMatch(
      /send it a message first/,
    );
    expect(HELD_SAID.policy).toMatch(/Settings › /);
    expect(HELD_SAID.your_level).toMatch(/Settings › /);
  });

  it("wakes a hibernated chat first, whatever else holds it", () => {
    expect(switchOf(IN, true)).toEqual({ to: "without", held: WAKE_FIRST });
    expect(switchOf({ ...IN, switch_held: "pool" }, true)?.held).toBe(HELD_SAID.pool);
  });
});
