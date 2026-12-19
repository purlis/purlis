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
 * `main` and `alternative` say `"aria-disabled"` with `"aria-busy"` while busy, and keep
 * `isDisabled` only for what the act needs and lacks. One disabled with a `tooltip` that is
 * always there keeps the focus already (#3116), so it is not counted; one whose tooltip may be
 * left out (`a ? "…" : undefined`) is.
 *
 * The source is read as text: a `main` or `alternative` object literal whose whole `isDisabled`
 * expression names a busy flag is found. A busy flag folded into another name first
 * (`const ready = … && !making`, then `isDisabled: !ready`) is not followed (#9953).
 */

/** The names a busy flag goes by in the window's source. */
const BUSY =
  /\b(?:busy|pending|loading|checking|saving|running|sending|deleting|making|removing|working|adding|creating|marking|writing|renaming|pinning|stopping|starting|signing|answering|publishing|opening|closing|copying|moving|updating|applying|submitting|fetching)\b/;

/**
 * Names that read as a busy flag in a file but say what the act lacks, not that it is at work,
 * per file, each with why. Only shrinks, and each entry is a reason, not a way past the guard.
 */
const NOT_AT_WORK: Record<string, readonly string[]> = {
  // Save and leave waits on the view's check, which is still to run: what the save lacks.
  "UnsavedWorkQuestion.tsx": ["checking"],
  // `busy` is another fix at work in the Doctor's dialog; this form's own act is `sending`.
  "GitIdentityForm.tsx": ["busy"],
};

/** The `main` and `alternative` object literals in `text`: `main={{ … }}` and `main: { … }`. */
function actions(text: string): string[] {
  return [...text.matchAll(/\b(?:main|alternative)(?:=\{|:\s*)\{/g)].map((found) => {
    let at = found.index + found[0].length;
    for (let depth = 1; depth > 0 && at < text.length; at++) {
      if (text[at] === "{") depth++;
      else if (text[at] === "}") depth--;
    }
    return text.slice(found.index + found[0].length, at - 1);
  });
}

/**
 * The whole expression `key` is given in an object literal's body, to the comma or the end that
 * closes it at its own depth: brackets and strings are stepped over, so `a || f(b, c)` is one.
 */
function valueOf(body: string, key: string): string | undefined {
  const named = new RegExp(`(?:^|[\\s,])["']?${key}["']?:\\s*`).exec(body);
  if (named === null) return undefined;
  const start = named.index + named[0].length;
  let depth = 0;
  let quote: string | undefined;
  let at = start;
  for (; at < body.length; at++) {
    const c = body[at];
    if (quote !== undefined) {
      if (c === "\\") at++;
      else if (c === quote) quote = undefined;
    } else if (c === '"' || c === "'" || c === "`") quote = c;
    else if ("([{".includes(c)) depth++;
    else if (")]}".includes(c)) {
      if (depth === 0) break;
      depth--;
    } else if (c === "," && depth === 0) break;
  }
  return body.slice(start, at).trim();
}

/** Whether a tooltip is always there: given, and never left out by a condition. */
const alwaysTipped = (tip: string | undefined): boolean =>
  tip !== undefined && !/\?|&&|\|\||\bundefined\b/.test(tip);

/** Whether an answer is disabled by a busy flag, with no hint that keeps it focusable. */
const disabledWhileBusy =
  (notAtWork: readonly string[] = []) =>
  (action: string): boolean => {
    const disabled = valueOf(action, "isDisabled");
    if (disabled === undefined) return false;
    const read = notAtWork.reduce(
      (text, name) => text.replace(new RegExp(`\\b${name}\\b`, "g"), ""),
      disabled,
    );
    return BUSY.test(read) && !alwaysTipped(valueOf(action, "tooltip"));
  };

/** Every file whose main actions are disabled while busy, with how many. */
function found(): Record<string, number> {
  const counted: Record<string, number> = {};
  const drawn = (name: string) => /\.tsx$/.test(name) && !/\.(test|stories)\.tsx$/.test(name);
  for (const file of sourceFiles(drawn)) {
    const text = withoutComments(readFileSync(join(SRC, file), "utf8"), "ts");
    const many = actions(text).filter(disabledWhileBusy(NOT_AT_WORK[file])).length;
    if (many > 0) counted[file] = many;
  }
  return counted;
}

describe("a main action at work (#9835)", () => {
  it("is never disabled by its busy flag", () => {
    expect(found()).toEqual({});
  });

  const busyIn = (text: string, notAtWork?: readonly string[]) =>
    actions(text).filter(disabledWhileBusy(notAtWork)).length;

  it("finds one disabled while busy, and leaves one unavailable while busy alone", () => {
    expect(busyIn("main={{ children: 'Go', isDisabled: busy, onPress: go }}")).toBe(1);
    expect(busyIn("main: { isDisabled: missing, 'aria-disabled': busy || undefined }")).toBe(0);
    expect(busyIn("main={{ isDisabled: busy, tooltip: BUSY, onPress: go }}")).toBe(0);
  });

  it("reads an alternative as it reads a main (#9850)", () => {
    expect(busyIn("alternative={{ children: 'Discard', isDisabled: busy }}")).toBe(1);
    expect(busyIn("alternative: { isDisabled: deleting, onPress: go }")).toBe(1);
  });

  it("reads the whole isDisabled expression, past a call's commas and a new line (#9850)", () => {
    expect(busyIn("main={{ isDisabled: same(a, b) || busy, onPress: go }}")).toBe(1);
    expect(busyIn("main={{ isDisabled:\n  typed === '' ||\n  saving,\n onPress: go }}")).toBe(1);
    expect(busyIn("main={{ isDisabled: same(a, b), onPress: () => go(busy) }}")).toBe(0);
  });

  it("knows a busy flag by the words checking, pending, loading and the rest (#9850)", () => {
    for (const flag of ["checking", "pending", "loading", "marking", "stopping", "pinning"])
      expect(busyIn(`main={{ isDisabled: ${flag}, onPress: go }}`)).toBe(1);
  });

  it("counts a busy main whose tooltip may be left out while it works (#9850)", () => {
    expect(busyIn("main={{ isDisabled: busy, tooltip: why ? WHY : undefined }}")).toBe(1);
    expect(busyIn("main={{ isDisabled: busy, tooltip: shown && WHY }}")).toBe(1);
    expect(busyIn("main={{ isDisabled: busy, tooltip: 'Wait for the check' }}")).toBe(0);
  });

  it("leaves a name a file says is not its act at work, and only that name", () => {
    expect(busyIn("main={{ isDisabled: blocked || checking }}", ["checking"])).toBe(0);
    expect(busyIn("main={{ isDisabled: checking || saving }}", ["checking"])).toBe(1);
  });
});
