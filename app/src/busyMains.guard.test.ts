// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/// <reference types="node" />
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { sourceFiles, SRC, withoutComments } from "./guards.testkit";

/**
 * **A main action is unavailable while it works, never disabled** (#9835, the button family's
 * busy answer, #3522). A disabled button cannot keep the focus, so when the core refuses the act
 * the keyboard is on the page, not on the answer that was pressed. A dialog's or a review page's
 * `main` says `"aria-disabled"` with `"aria-busy"` while busy, and keeps `isDisabled` only for
 * what the act needs and lacks. One disabled with a `tooltip` keeps the focus already (#3116), so
 * it is not counted.
 *
 * The source is read as text: a `main` object literal whose `isDisabled` names a busy flag is
 * found. {@link DEBT} lists the ones drawn so before this guard, per file; it only shrinks.
 */

/** The names a busy flag goes by in the window's source. */
const BUSY = /\b(?:busy|saving|running|sending|deleting|making|removing|working|adding|creating)\b/;

/** Main actions still disabled while they work, per file, until each is moved (#9850). */
const DEBT: Record<string, number> = {
  "AddDockerPool.tsx": 1,
  "DeleteWorkspace.tsx": 1,
  "GitIdentityForm.tsx": 1,
  "NewBranch.tsx": 1,
  "RemovePersona.tsx": 1,
  "SkillPage.tsx": 3,
  "VaultTab.tsx": 1,
  "settings/oneLogin.tsx": 1,
};

/** The `main` object literals in `text`: `main={{ … }}` and `main: { … }`. */
function mains(text: string): string[] {
  return [...text.matchAll(/\bmain(?:=\{|:\s*)\{/g)].map((found) => {
    let at = found.index + found[0].length;
    for (let depth = 1; depth > 0 && at < text.length; at++) {
      if (text[at] === "{") depth++;
      else if (text[at] === "}") depth--;
    }
    return text.slice(found.index, at);
  });
}

/** Whether a `main` is disabled by a busy flag, with no hint that keeps it focusable. */
const disabledWhileBusy = (main: string): boolean => {
  const disabled = /isDisabled:\s*([^,\n]*)/.exec(main);
  return disabled !== null && BUSY.test(disabled[1]) && !/\btooltip:/.test(main);
};

/** Every file whose main actions are disabled while busy, with how many. */
function found(): Record<string, number> {
  const counted: Record<string, number> = {};
  const drawn = (name: string) => /\.tsx$/.test(name) && !/\.(test|stories)\.tsx$/.test(name);
  for (const file of sourceFiles(drawn)) {
    const text = withoutComments(readFileSync(join(SRC, file), "utf8"), "ts");
    const many = mains(text).filter(disabledWhileBusy).length;
    if (many > 0) counted[file] = many;
  }
  return counted;
}

describe("a main action at work (#9835)", () => {
  it("is never disabled by its busy flag, but for the debt already listed", () => {
    expect(found()).toEqual(DEBT);
  });

  it("finds one disabled while busy, and leaves one unavailable while busy alone", () => {
    const busyIn = (text: string) => mains(text).filter(disabledWhileBusy).length;
    expect(busyIn("main={{ children: 'Go', isDisabled: busy, onPress: go }}")).toBe(1);
    expect(busyIn("main: { isDisabled: missing, 'aria-disabled': busy || undefined }")).toBe(0);
    expect(busyIn("main={{ isDisabled: busy, tooltip: BUSY, onPress: go }}")).toBe(0);
  });
});
