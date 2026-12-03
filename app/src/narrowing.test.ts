// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import {
  NARROWED_NOWHERE,
  narrowed,
  narrowingOf,
  narrowingsKept,
  narrowingsSaid,
  renamedIn,
  widened,
} from "./narrowing";
import type { Place } from "./pieceViews";

const fix: Place = { workspace: "alpha", repo: "svc", piece: "fix" };
const own: Place = { workspace: "alpha", repo: "svc", piece: null };
const web: Place = { workspace: "beta", repo: "web", piece: null };

describe("one narrowing value per workspace (R-376, N1)", () => {
  it("narrowing_x_then_y_keeps_only_y", () => {
    const x = narrowed(NARROWED_NOWHERE, "alpha", fix);
    const y = narrowed(x, "alpha", own);
    expect(narrowingOf(y, "alpha")).toEqual(own);
    // No stack: widening after X then Y is the whole workspace, never X.
    expect(narrowingOf(widened(y, "alpha"), "alpha")).toBeUndefined();
  });

  it("keeps each workspace's value apart", () => {
    const both = narrowed(narrowed(NARROWED_NOWHERE, "alpha", fix), "beta", web);
    expect(narrowingOf(both, "alpha")).toEqual(fix);
    expect(narrowingOf(both, "beta")).toEqual(web);
    expect(narrowingOf(widened(both, "alpha"), "beta")).toEqual(web);
  });

  it("refuses a place of another workspace than the one it narrows", () => {
    expect(() => narrowed(NARROWED_NOWHERE, "beta", fix)).toThrow();
  });

  it("answers the same value for a narrow to where it already is, and for a widen of nothing", () => {
    const x = narrowed(NARROWED_NOWHERE, "alpha", fix);
    expect(narrowed(x, "alpha", { ...fix })).toBe(x);
    expect(widened(NARROWED_NOWHERE, "alpha")).toBe(NARROWED_NOWHERE);
  });

  it("a_workspace_rename_re_keys_focuses: the window's value for beta is alpha's", () => {
    const both = narrowed(narrowed(NARROWED_NOWHERE, "alpha", fix), "gamma", {
      workspace: "gamma",
      repo: "x",
      piece: null,
    });
    const moved = renamedIn(both, "alpha", "beta");
    expect(narrowingOf(moved, "alpha")).toBeUndefined();
    expect(narrowingOf(moved, "beta")).toEqual({ ...fix, workspace: "beta" });
    expect(narrowingOf(moved, "gamma")).toEqual(both.gamma);
    expect(renamedIn(both, "nope", "beta")).toBe(both);
  });

  it("is said to the core as one entry per workspace, and read back the same", () => {
    const both = narrowed(narrowed(NARROWED_NOWHERE, "alpha", fix), "beta", web);
    const said = narrowingsSaid(both);
    expect(said).toEqual([fix, web]);
    expect(narrowingsKept(said)).toEqual(both);
  });
});
