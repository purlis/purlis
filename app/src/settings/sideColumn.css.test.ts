// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { SRC } from "../guards.testkit";
import { DEFAULT_TEXT, MOST_TEXT } from "../textSize";

/**
 * **Settings' side column grows with the text** (#10008): its width is the design's 236 px (R37)
 * at the default text size and a share of the root's size at every other, as the words in it are,
 * so the level switcher's words stay whole. `Cover.stories.tsx` measures them at the largest.
 */
describe("Settings' side column", () => {
  const css = readFileSync(join(SRC, "App.css"), "utf8");
  const rule = /\n\.ui-settings \{[^}]*grid-template-columns: calc\((\d+)rem \/ (\d+)\) /.exec(css);
  const at = (text: number) => (Number(rule?.[1]) / Number(rule?.[2])) * text;

  it("is 236 px at the default text size", () => {
    expect(at(DEFAULT_TEXT.window)).toBe(236);
  });

  it("is as much wider at the largest as the text is", () => {
    expect(at(MOST_TEXT)).toBeCloseTo((236 * MOST_TEXT) / DEFAULT_TEXT.window);
  });
});
