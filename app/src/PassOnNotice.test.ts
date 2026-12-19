// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import type { PassOnShown } from "./bindings";
import { passOnRow } from "./PassOnNotice";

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
