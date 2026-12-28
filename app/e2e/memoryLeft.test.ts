// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { describe, expect, it } from "vitest";
import { memoryLeftReport } from "./memoryLeft";

const linux = (mb: number) => ({ webContentKb: mb * 1024, webContentFootprintKb: null });

describe("the web view's memory left after each round of stress (#10589)", () => {
  it("heads its table with the memory before any chat opened", () => {
    const report = memoryLeftReport("ubuntu");

    expect(report("nothing open", linux(2840))).toBe(
      "\n### The web view's memory left after every chat closed (ubuntu)\n\n" +
        "| After | Memory | Over the start |\n| --- | --- | --- |\n" +
        "| nothing open | 2840 MB | |\n",
    );
  });

  it("says of each round what is left, and how far over the start that is", () => {
    const report = memoryLeftReport("ubuntu");
    report("nothing open", linux(2840));

    expect(report("round 1", linux(3680))).toBe("| round 1 | 3680 MB | +840 MB |\n");
    expect(report("round 2", linux(2800))).toBe("| round 2 | 2800 MB | -40 MB |\n");
  });

  it("reads the footprint where there is one: resident memory reads far low on macOS", () => {
    const report = memoryLeftReport("macos");
    report("nothing open", { webContentKb: 100 * 1024, webContentFootprintKb: 500 * 1024 });

    expect(report("round 1", { webContentKb: 90 * 1024, webContentFootprintKb: 900 * 1024 })).toBe(
      "| round 1 | 900 MB | +400 MB |\n",
    );
  });
});
