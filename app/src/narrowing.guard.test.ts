// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { sourceFiles, SRC } from "./guards.testkit";

/**
 * **One narrowing state** (R-376, N1 #8178; design UI.6): each workspace's value on the cockpit
 * `focus` path is the window's only narrowing state, and `pickedSpot`, the Explorer's pick that
 * stood beside it, retired into it. Nothing in the window's source names it, or sets it, again.
 */
describe("the window's narrowing (R-376)", () => {
  it("no_window_code_names_picked_spot", () => {
    const code = (name: string) =>
      /\.(?:tsx?|jsx?)$/.test(name) && !name.endsWith(".guard.test.ts");
    const naming = sourceFiles(code).filter((file) =>
      /\b(?:set)?pickedSpot\b/i.test(readFileSync(join(SRC, file), "utf8")),
    );
    expect(naming).toEqual([]);
  });
});
