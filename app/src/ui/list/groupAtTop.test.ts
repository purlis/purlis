// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it, vi } from "vitest";
import { groupAtTop, tellsOnceAGroup } from "./groupAtTop";

/** Three groups, 100 px apart with an 8 px gap after each, as a list drawn in part places them. */
const GROUPS = [
  { id: "needs", top: 0, bottom: 92 },
  { id: "working", top: 100, bottom: 192 },
  { id: "finished", top: 200, bottom: 292 },
];

describe("which group is open at the top of a list (R-452)", () => {
  it("is the group whose box holds the list's top line", () => {
    expect(groupAtTop(GROUPS, 0)).toBe("needs");
    expect(groupAtTop(GROUPS, 150)).toBe("working");
    expect(groupAtTop(GROUPS, 291)).toBe("finished");
  });

  it("is still the group above while the top line is in the gap after it", () => {
    expect(groupAtTop(GROUPS, 95)).toBe("needs");
  });

  it("is the next group from the line its box starts on", () => {
    expect(groupAtTop(GROUPS, 100)).toBe("working");
  });

  it("is no group while the top line is above every group", () => {
    expect(groupAtTop(GROUPS, -1)).toBeUndefined();
  });

  it("reads the groups in their places, whatever order they are drawn in", () => {
    expect(groupAtTop([GROUPS[2], GROUPS[0], GROUPS[1]], 150)).toBe("working");
  });
});

describe("a list drawn in part tells its caller which group is open (R-452)", () => {
  it("tells each group once as the top reaches it, and nothing while it stays", () => {
    const told = vi.fn();
    const tell = tellsOnceAGroup();
    tell("needs", told);
    tell("needs", told);
    tell("working", told);
    tell("working", told);
    tell("finished", told);
    expect(told.mock.calls).toEqual([["needs"], ["working"], ["finished"]]);
  });

  it("tells a group again once the top has left it and come back", () => {
    const told = vi.fn();
    const tell = tellsOnceAGroup();
    tell("needs", told);
    tell("working", told);
    tell("needs", told);
    expect(told.mock.calls).toEqual([["needs"], ["working"], ["needs"]]);
  });

  it("tells no group once the top is above every group", () => {
    const told = vi.fn();
    const tell = tellsOnceAGroup();
    tell("needs", told);
    tell(undefined, told);
    expect(told.mock.calls).toEqual([["needs"], [undefined]]);
  });
});
