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
 * Names that read as a busy flag in one answer but say what its act lacks, not that it is at
 * work, each with why. Keyed by the file and the answer's own words (its `children`), so another
 * answer in the same file whose busy flag has the same name is still counted (#9850's review).
 * Only shrinks, and each entry is a reason, not a way past the guard.
 */
const NOT_AT_WORK: readonly { file: string; action: string; name: string }[] = [
  // Save and leave waits on the view's check, which is still to run: what the save lacks.
  { file: "UnsavedWorkQuestion.tsx", action: "Save and leave", name: "checking" },
];

/** The names `NOT_AT_WORK` leaves in the answer `action` of `file`. */
const notAtWorkIn = (file: string, action: string): string[] => {
  const words = valueOf(action, "children");
  return NOT_AT_WORK.filter((one) => one.file === file && words === JSON.stringify(one.action)).map(
    (one) => one.name,
  );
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

/**
 * Whether a tooltip is always there: given, never left out by a condition, and not a bare name,
 * which may hold `undefined` (`tooltip: hint`). A constant in capitals (`tooltip: BUSY`) is
 * taken as there, as a string or a call is.
 */
const alwaysTipped = (tip: string | undefined): boolean =>
  tip !== undefined &&
  !/\?|&&|\|\||\bundefined\b/.test(tip) &&
  !/^[a-z_$][\w$]*(?:\.[\w$]+)*$/.test(tip);

/** Whether an answer is disabled by a busy flag, with no hint that keeps it focusable; the
 *  names `notAtWork` gives for it are left out. */
const disabledWhileBusy =
  (notAtWork: (action: string) => readonly string[] = () => []) =>
  (action: string): boolean => {
    const disabled = valueOf(action, "isDisabled");
    if (disabled === undefined) return false;
    const read = notAtWork(action).reduce(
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
    const many = actions(text).filter(
      disabledWhileBusy((action) => notAtWorkIn(file, action)),
    ).length;
    if (many > 0) counted[file] = many;
  }
  return counted;
}

describe("a main action at work (#9835)", () => {
  it("is never disabled by its busy flag", () => {
    expect(found()).toEqual({});
  });

  const busyIn = (text: string, file = "Any.tsx") =>
    actions(text).filter(disabledWhileBusy((action) => notAtWorkIn(file, action))).length;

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

  it("counts a tooltip given as a bare name as one that may be left out", () => {
    expect(busyIn("main={{ isDisabled: busy, tooltip: hint }}")).toBe(1);
    expect(busyIn("main={{ isDisabled: busy, tooltip: props.hint }}")).toBe(1);
    expect(busyIn("main={{ isDisabled: busy, tooltip: BUSY_TIP }}")).toBe(0);
    expect(busyIn("main={{ isDisabled: busy, tooltip: tipOf(busy) }}")).toBe(0);
  });

  it("leaves a name only in the answer it is listed for, and only that name", () => {
    const save = (disabled: string) =>
      `main={{ children: "Save and leave", isDisabled: ${disabled} }}`;
    const question = "UnsavedWorkQuestion.tsx";
    expect(busyIn(save("blocked || checking"), question)).toBe(0);
    expect(busyIn(save("checking || saving"), question)).toBe(1);
    // Another answer of the same file, or the same answer in another file, is counted.
    expect(busyIn(`alternative={{ children: "Discard", isDisabled: checking }}`, question)).toBe(1);
    expect(busyIn(save("blocked || checking"), "Other.tsx")).toBe(1);
  });
});
