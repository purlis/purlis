// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { notCarriedSaid } from "./notCarried";

describe("what a held runner's Notice says of the conversations not carried", () => {
  it("names the chats of each reason", () => {
    expect(
      notCarriedSaid([
        { why: { why: "opencode" }, chats: ["Fix the login"], unnamed: 0 },
        { why: { why: "no_profile", profile: "Work" }, chats: ["Docs", "Tests"], unnamed: 1 },
      ]),
    ).toBe(
      "Chat Fix the login: opencode keeps its conversations in a form purlis cannot copy. " +
        "Chats Docs, Tests and 1 more: the pool's runner does not keep profile Work.",
    );
  });

  it("counts the chats it has no name for", () => {
    const of = (unnamed: number) =>
      notCarriedSaid([{ why: { why: "differs" }, chats: [], unnamed }]);
    expect(of(1)).toMatch(/^1 chat purlis has no name for: /);
    expect(of(3)).toMatch(/^3 chats purlis has no names for: /);
    expect(of(0)).toMatch(/^Its conversations: /);
  });

  it("names five chats and counts the rest", () => {
    const chats = ["a", "b", "c", "d", "e", "f", "g"];
    expect(notCarriedSaid([{ why: { why: "not_written" }, chats, unnamed: 2 }])).toBe(
      "Chats a, b, c, d, e and 4 more: the copy to the pool's runner failed.",
    );
  });
});
