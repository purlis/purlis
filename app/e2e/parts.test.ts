// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { SPEC_TIMES, specsOfPart } from "./parts.js";

/** A run's spec files in the order a directory listing may hand them over. */
const FILES = [
  "tab-chip.e2e.ts",
  "activity.e2e.ts",
  "projects.e2e.ts",
  "pane-notices.e2e.ts",
  "panes.e2e.ts",
  "skill-studio.e2e.ts",
  "skill-studio-drafts.e2e.ts",
  "your-repos.e2e.ts",
  "palette.e2e.ts",
  "project-switch.e2e.ts",
];

describe("the scenario specs a part runs", () => {
  it("runs every spec when the run is not split", () => {
    expect(specsOfPart(FILES, undefined)).toEqual([
      "activity.e2e.ts",
      "palette.e2e.ts",
      "pane-notices.e2e.ts",
      "panes.e2e.ts",
      "project-switch.e2e.ts",
      "projects.e2e.ts",
      "skill-studio-drafts.e2e.ts",
      "skill-studio.e2e.ts",
      "tab-chip.e2e.ts",
      "your-repos.e2e.ts",
    ]);
  });

  it("cuts Linux's three parts at the names chosen by measured time", () => {
    expect(specsOfPart(FILES, "1/3")).toEqual(["activity.e2e.ts", "palette.e2e.ts"]);
    expect(specsOfPart(FILES, "2/3")).toEqual([
      "pane-notices.e2e.ts",
      "panes.e2e.ts",
      "project-switch.e2e.ts",
    ]);
    expect(specsOfPart(FILES, "3/3")).toEqual([
      "projects.e2e.ts",
      "skill-studio-drafts.e2e.ts",
      "skill-studio.e2e.ts",
      "tab-chip.e2e.ts",
      "your-repos.e2e.ts",
    ]);
  });

  it("cuts two parts where the second starts at projects, as WebdriverIO's halves did", () => {
    expect(specsOfPart(FILES, "1/2")).toEqual([
      "activity.e2e.ts",
      "palette.e2e.ts",
      "pane-notices.e2e.ts",
      "panes.e2e.ts",
      "project-switch.e2e.ts",
    ]);
    expect(specsOfPart(FILES, "2/2")).toEqual([
      "projects.e2e.ts",
      "skill-studio-drafts.e2e.ts",
      "skill-studio.e2e.ts",
      "tab-chip.e2e.ts",
      "your-repos.e2e.ts",
    ]);
  });

  it("gives a new spec to exactly one part, whatever its name", () => {
    const withNew = [...FILES, "aaa.e2e.ts", "pane-zz.e2e.ts", "zzz.e2e.ts"];
    const parts = [1, 2, 3].map((k) => specsOfPart(withNew, `${k}/3`));
    expect(parts.flat().sort()).toEqual([...withNew].sort());
    expect(parts[0]).toContain("aaa.e2e.ts");
    expect(parts[1]).toContain("pane-zz.e2e.ts");
    expect(parts[2]).toContain("zzz.e2e.ts");
  });

  it("refuses a split it has no cuts for, rather than run a wrong share", () => {
    expect(() => specsOfPart(FILES, "1/5")).toThrow(/no cuts for 5 parts/);
    expect(() => specsOfPart(FILES, "5/4")).toThrow(/part 5 of 4/);
    expect(() => specsOfPart(FILES, "half")).toThrow(/k\/n/);
  });
});

/** Seconds a spec took, as `spec-times.json` records them. */
const TIMES = {
  "activity.e2e.ts": 10,
  "palette.e2e.ts": 50,
  "pane-notices.e2e.ts": 20,
  "panes.e2e.ts": 90,
  "project-switch.e2e.ts": 60,
  "projects.e2e.ts": 40,
  "skill-studio-drafts.e2e.ts": 30,
  "skill-studio.e2e.ts": 45,
  "tab-chip.e2e.ts": 15,
  "your-repos.e2e.ts": 25,
};

const FOUR = [1, 2, 3, 4].map((k) => `${k}/4`);
const seconds = (part: string[], times: Record<string, number>) =>
  part.reduce((sum, name) => sum + times[name], 0);

describe("the four macOS parts, weighed by spec-times.json", () => {
  it("puts the longest spec first into the lightest part, and runs each part in name order", () => {
    // 90 | 60 | 50 | 45, then 40 to the 45, 30 to the 50, 25 to the 60, 20 to the 80, 15 to
    // the first of the two at 85, and 10 to the other.
    const parts = FOUR.map((part) => specsOfPart(FILES, part, TIMES));
    expect(parts).toEqual([
      ["panes.e2e.ts"],
      ["project-switch.e2e.ts", "tab-chip.e2e.ts", "your-repos.e2e.ts"],
      ["pane-notices.e2e.ts", "palette.e2e.ts", "skill-studio-drafts.e2e.ts"].sort(),
      ["activity.e2e.ts", "projects.e2e.ts", "skill-studio.e2e.ts"],
    ]);
    expect(parts.map((part) => seconds(part, TIMES))).toEqual([90, 100, 100, 95]);
  });

  it("runs every spec exactly once across the four parts", () => {
    const parts = FOUR.map((part) => specsOfPart(FILES, part, TIMES));
    expect(parts.flat().sort()).toEqual([...FILES].sort());
    expect(new Set(parts.flat()).size).toBe(FILES.length);
  });

  it("cuts the same parts whatever order the files come in", () => {
    const reversed = [...FILES].reverse();
    for (const part of FOUR)
      expect(specsOfPart(reversed, part, TIMES)).toEqual(specsOfPart(FILES, part, TIMES));
  });

  it("cuts the same parts when two specs took the same time", () => {
    const even = Object.fromEntries(FILES.map((name) => [name, 30]));
    const once = FOUR.map((part) => specsOfPart(FILES, part, even));
    const again = FOUR.map((part) => specsOfPart([...FILES].reverse(), part, even));
    expect(again).toEqual(once);
    expect(once.map((part) => part.length)).toEqual([3, 3, 2, 2]);
  });

  it("weighs a spec the file has not measured as the middle one of those it has", () => {
    // The lower middle of TIMES is 30: `new` weighs that, and runs once.
    const withNew = [...FILES, "new.e2e.ts"];
    const parts = FOUR.map((part) => specsOfPart(withNew, part, TIMES));
    expect(parts.flat().filter((name) => name === "new.e2e.ts")).toHaveLength(1);
    expect(parts.flat().sort()).toEqual([...withNew].sort());
  });

  it("splits the specs on disk into four parts within a minute of each other", () => {
    const onDisk = readdirSync(join(dirname(fileURLToPath(import.meta.url)), "specs")).filter(
      (name) => name.endsWith(".e2e.ts") && name in SPEC_TIMES,
    );
    const parts = FOUR.map((part) => specsOfPart(onDisk, part));
    expect(parts.flat().sort()).toEqual([...onDisk].sort());
    const loads = parts.map((part) => seconds(part, SPEC_TIMES));
    expect(Math.max(...loads) - Math.min(...loads)).toBeLessThan(60);
  });
});
