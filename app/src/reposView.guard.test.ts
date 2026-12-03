// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
import { readFileSync } from "node:fs";
import { basename, join } from "node:path";
import { describe, expect, it } from "vitest";
import { sourceFiles, SRC, withoutComments } from "./guards.testkit";

/**
 * **The Repos view draws words; the core makes them** (M1, #8151; design §7.1, UI.9). Each row's
 * name, second line, trail and tip arrive made in `purlis_core::reposmodel`, from the row's state
 * and from `sweep::Limits`, so the window computes none and states no limit of its own.
 */

/** The Repos view's code: its component, its follow and its model's helpers, never stories. */
const theView = (name: string) =>
  /^(ReposView|reposView|reposModel)/.test(basename(name)) &&
  /\.tsx?$/.test(name) &&
  !/\.stories\.tsx?$/.test(name) &&
  !/\.(test|guard\.test)\.tsx?$/.test(name);

const read = (file: string) => withoutComments(readFileSync(join(SRC, file), "utf8"), "ts");

/** The numbers `sweep::Limits` holds, as a sentence would state them (R-003, C69). */
const LIMIT_LITERALS = ["15 GB", "50 GB", "7 days", "24 hours", "30 days"];

/** The prototype's row logic (#7997), moved into Rust beside `finished.rs` (R-286). */
const ROW_LOGIC = [
  "secondLine",
  "trailWords",
  "stillHere",
  "putAwayStays",
  "removeStays",
  "branchGoes",
  "needsAction",
  "needsCount",
  "underPressure",
  "branchWords",
];

/** Where `text` states one of the limits' numbers, or names one of the moved functions. */
const limitsStated = (text: string) => LIMIT_LITERALS.filter((said) => text.includes(said));
const rowLogicNamed = (text: string) =>
  ROW_LOGIC.filter((name) => new RegExp(`\\b${name}\\b`).test(text));

describe("the Repos view (M1)", () => {
  it("finds its own code", () => {
    expect(sourceFiles(theView).length).toBeGreaterThan(2);
  });

  it("states no number of sweep::Limits in its copy: each comes from the core (R-003)", () => {
    expect(limitsStated('const said = "Below 15 GB free, no new task folder.";')).toEqual([
      "15 GB",
    ]);
    const stating = sourceFiles(theView).flatMap((file) =>
      limitsStated(read(file)).map((said) => `${file}: ${said}`),
    );
    expect(stating).toEqual([]);
  });

  it("computes no row words: none of the prototype's ten row functions is in app/src outside stories (R-286)", () => {
    expect(rowLogicNamed("export function trailWords(row) {}")).toEqual(["trailWords"]);
    const naming = sourceFiles(
      (name) => /\.tsx?$/.test(name) && !/\.stories\.tsx?$/.test(name),
    ).flatMap((file) =>
      rowLogicNamed(read(file))
        .filter(() => !file.endsWith("reposView.guard.test.ts"))
        .map((name) => `${file}: ${name}`),
    );
    expect(naming).toEqual([]);
  });

  it("keeps nothing in localStorage: what it folds is the workspace's stored view (R-454)", () => {
    const keeping = sourceFiles(theView).filter((file) => /\blocalStorage\b/.test(read(file)));
    expect(keeping).toEqual([]);
  });
});
