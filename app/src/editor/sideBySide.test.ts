// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { Text } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { lineNow } from "./sideBySide";

const numbered = (what: string, count: number) =>
  Array.from({ length: count }, (_, at) => `${what} ${at + 1}`);

/** The line a person who reads line `line` of `was` reads once it became `now`. */
function readNow(was: string[], now: string[], line: number): string {
  const [before, after] = [Text.of([...was, ""]), Text.of([...now, ""])];
  return after.lineAt(lineNow(before, after, before.line(line).from)).text;
}

describe("the line being read, once the text changed (#11107)", () => {
  const [above, below] = [numbered("above", 10), numbered("below", 10)];

  it("is the same line where it still exists, whatever came or went above it", () => {
    const was = [...above, ...below];
    expect(readNow(was, ["first", "second", ...was], 13)).toBe("below 3");
    expect(readNow(was, was.slice(5), 13)).toBe("below 3");
  });

  it("is the next line that is left where it was taken away", () => {
    const gone = numbered("gone", 6);
    expect(readNow([...above, ...gone, ...below], [...above, ...below], 13)).toBe("below 1");
  });

  it("is as far into a block written again as it was, and no further than its end", () => {
    const was = [...above, ...numbered("old", 40), ...below];
    expect(readNow(was, [...above, ...numbered("NEW", 40), ...below], 35)).toBe("NEW 25");
    expect(readNow(was, [...above, ...numbered("NEW", 5), ...below], 35)).toBe("NEW 5");
  });
});
