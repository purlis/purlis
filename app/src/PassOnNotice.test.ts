// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import type { PassOnShown } from "./bindings";
import { joinedSince, passOnRow } from "./PassOnNotice";

const root = (over: Partial<PassOnShown> = {}): PassOnShown => ({
  session: 3,
  name: "steward 3",
  persona: "steward",
  state: "not_asked",
  waiting: [],
  held: null,
  ...over,
});

describe("a root's row in its chat's menu", () => {
  it("offers the answer while no task waits on its question", () => {
    expect(passOnRow(root())).toEqual({ persona: "steward", runs: false });
    expect(passOnRow(root({ state: "run" }))).toEqual({ persona: "steward", runs: true });
    expect(passOnRow(root({ state: "lapsed" }))).toEqual({ persona: "steward", runs: false });
  });

  it("offers nothing while tasks wait, so only the Notice that lists them answers", () => {
    expect(
      passOnRow(root({ state: "asked", waiting: [{ id: 0, name: "tidy up", brief: "" }] })),
    ).toBeUndefined();
  });

  it("offers nothing under a policy that keeps every task sandboxed, nor for no root", () => {
    expect(
      passOnRow(root({ held: "Your organisation keeps every chat sandboxed." })),
    ).toBeUndefined();
    expect(passOnRow(undefined)).toBeUndefined();
  });
});

describe("the tasks marked new on a question's list", () => {
  it("are none at the first draw", () => {
    expect(joinedSince([1, 2], [1, 2])).toEqual([]);
  });

  it("keep a task's mark when another task is cancelled after it joined", () => {
    // A and B drawn, C joins, then A is cancelled: C is still new.
    expect(joinedSince([1, 2], [1, 2, 3])).toEqual([3]);
    expect(joinedSince([1, 2], [2, 3])).toEqual([3]);
  });

  it("keep every task that joined since the first draw, not only the last one", () => {
    expect(joinedSince([1], [1, 2, 3])).toEqual([2, 3]);
  });
});
