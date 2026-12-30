// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { stopsAtItsEnd } from "./overscroll";

/**
 * **Nothing in the window rubber-bands, and nothing keeps a wheel it cannot use** (#10940). The
 * operator saw the whole window's chrome pulled down by macOS's elastic overscroll and asked for
 * it gone. Switched off on every element, it also kept the wheel on a cut name and on a code box.
 * jsdom computes no stylesheet, so this reads the rules as text and runs the build's step on
 * rules; `Wheel.stories.tsx` turns a real wheel in the built stylesheet.
 */
describe("overscroll", () => {
  const css = readFileSync(join(process.cwd(), "src/App.css"), "utf8").replace(
    /\/\*[\s\S]*?\*\//g,
    "",
  );
  /** What App.css's rule for exactly `selector` declares. */
  const rule = (selector: string) =>
    [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
      .filter(([, of]) => of?.trim() === selector)
      .map(([, , declared]) => declared)
      .join("");

  it("is off for the window, so nothing scrolled in it moves or bounces the page", () => {
    expect(rule(":root,\nbody")).toMatch(/overscroll-behavior:\s*none\s*;/);
  });

  it("is not switched off on every element, where what cannot scroll would keep the wheel", () => {
    expect(rule("*")).toMatch(/box-sizing/);
    expect(rule("*")).not.toMatch(/overscroll-behavior/);
  });

  it("is off for what scrolls with no rule of ours saying so", () => {
    expect(rule("textarea")).toMatch(/overscroll-behavior-y:\s*none/);
    expect(rule(".light-editor .cm-scroller")).toMatch(/overscroll-behavior:\s*none/);
  });

  it("lets the wheel through the merge view's sides, which their box scrolls up and down", () => {
    expect(rule(".light-editor.merge .cm-scroller")).toMatch(/overscroll-behavior-y:\s*auto/);
  });
});

/** The declarations the build's step adds to a rule that declares `declared`. */
function added(declared: Record<string, string>): Record<string, string> {
  const nodes = Object.entries(declared).map(([prop, value]) => ({ type: "decl", prop, value }));
  const appended: Record<string, string> = {};
  stopsAtItsEnd().Rule({
    nodes,
    append: ({ prop, value }) => {
      appended[prop] = value;
    },
  });
  return appended;
}

describe("the build's step", () => {
  it("stops a box at its end on each axis its rule makes it scroll, and on no other", () => {
    expect(added({ overflow: "auto" })).toEqual({ "overscroll-behavior": "none" });
    expect(added({ "overflow-y": "auto" })).toEqual({ "overscroll-behavior-y": "none" });
    expect(added({ "overflow-x": "scroll" })).toEqual({ "overscroll-behavior-x": "none" });
    expect(added({ overflow: "hidden auto" })).toEqual({ "overscroll-behavior-y": "none" });
    expect(added({ "overflow-x": "auto", "overflow-y": "hidden" })).toEqual({
      "overscroll-behavior-x": "none",
    });
  });

  it("adds nothing to a box that only hides what it has no room for", () => {
    expect(added({ overflow: "hidden" })).toEqual({});
    expect(added({ overflow: "clip" })).toEqual({});
    expect(added({ color: "inherit" })).toEqual({});
  });

  it("leaves a rule that says its own, and so a rule it has been to", () => {
    expect(added({ overflow: "auto", "overscroll-behavior": "contain" })).toEqual({});
    expect(added({ "overflow-y": "auto", "overscroll-behavior-y": "none" })).toEqual({});
  });
});
