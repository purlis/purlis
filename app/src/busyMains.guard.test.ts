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
 * expression names a busy flag is found, and so is one whose expression names a `const` of the
 * file that does, one level down (`const ready = … && !making`, then `isDisabled: !ready`,
 * #9953). Each `{ … }` branch of a `main` given by a condition is read as one (#9953's
 * re-check). Not read: a `main` built elsewhere and passed by name or by a call, and a `const`
 * two levels down.
 */

/** The names a busy flag goes by in the window's source. */
const BUSY =
  /\b(?:busy|pending|loading|checking|saving|running|sending|deleting|making|removing|working|adding|creating|marking|writing|renaming|pinning|unpinning|stopping|starting|signing|answering|publishing|opening|closing|copying|moving|updating|applying|submitting|fetching|comparing|pairing|regenerating)\b/;

/**
 * Names that read as a busy flag in one answer but say what its act lacks, not that it is at
 * work, each with why. Keyed by the file and the answer's own words (its `children`), so another
 * answer in the same file whose busy flag has the same name is still counted (#9850's review).
 * Only shrinks, and each entry is a reason, not a way past the guard.
 */
const NOT_AT_WORK: readonly { file: string; action: string; name: string }[] = [
  // Save and leave waits on the view's check, which is still to run: what the save lacks.
  { file: "UnsavedWorkQuestion.tsx", action: "Save and leave", name: "checking" },
  // A secret's value leaves its box at the press, so from then on it is in the call: what the
  // act has, not its busy flag, which its `"aria-disabled"` says (#9953).
  { file: "SecretValueDialog.tsx", action: "doing", name: "writing" },
  // The studio's busy is another change at work, never this dialog's: Review and Remove source
  // close the dialog as they are pressed, and the tooltip says why while busy holds them.
  { file: "SkillSources.tsx", action: "Review", name: "busy" },
  { file: "SkillSources.tsx", action: "Remove source", name: "busy" },
];

/** The names `NOT_AT_WORK` leaves in the answer `action` of `file`: one listed by its words, or
 *  by the name its words are given in (`children: doing`). */
const notAtWorkIn = (file: string, action: string): string[] => {
  const words = valueOf(action, "children");
  return NOT_AT_WORK.filter(
    (one) => one.file === file && (words === JSON.stringify(one.action) || words === one.action),
  ).map((one) => one.name);
};

/**
 * The `main` and `alternative` object literals in `text`: `main={{ … }}` and `main: { … }`, and
 * each `{ … }` branch of one given by a condition (`main={a ? { … } : { … }}`).
 */
function actions(text: string): string[] {
  return [...text.matchAll(/\b(?:main|alternative)(?:=\{|:)\s*/g)].flatMap((found) => {
    const start = found.index + found[0].length;
    return literals(text.slice(start, endOf(text, start)));
  });
}

/**
 * Where the expression that starts at `start` ends: at the comma or the closing bracket at its
 * own depth. Brackets are counted plainly, as a `{ … }` in a string is rare in an answer.
 */
function endOf(text: string, start: number): number {
  let depth = 0;
  for (let at = start; at < text.length; at++) {
    const c = text[at];
    if ("([{".includes(c)) depth++;
    else if (")]}".includes(c)) {
      if (depth === 0) return at;
      depth--;
    } else if ((c === "," || c === ";") && depth === 0) return at;
  }
  return text.length;
}

/** The bodies of the object literals at the top of `expression`: itself, when it is one, or each
 *  branch of a condition that is one. A call or a name gives none. */
function literals(expression: string): string[] {
  const bodies: string[] = [];
  let depth = 0;
  let open = -1;
  for (let at = 0; at < expression.length; at++) {
    const c = expression[at];
    if ("([{".includes(c)) {
      if (depth === 0 && c === "{") open = at;
      depth++;
    } else if (")]}".includes(c)) {
      depth--;
      if (depth === 0 && c === "}" && open >= 0) bodies.push(expression.slice(open + 1, at));
      if (depth === 0) open = -1;
    }
  }
  return bodies;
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

/**
 * `disabled` without the part a tooltip covers: a name the answer is disabled by exactly when it
 * holds something, and shows as its tooltip then (`isDisabled: why !== undefined || …,
 * tooltip: why`), keeps the focus, so only the rest of the expression is read.
 */
const uncovered = (disabled: string, tip: string | undefined): string =>
  tip !== undefined && /^[A-Za-z_]\w*$/.test(tip)
    ? disabled.replace(`${tip} !== undefined`, "")
    : disabled;

/**
 * `expression` with what each name it uses holds put next to it, one level down: the nearest
 * `const` of that name in `text` before the answer, at `at`, since a file may hold one per dialog.
 */
function withConsts(expression: string, text: string, at: number): string {
  const before = at < 0 ? text : text.slice(0, at);
  const names = new Set(expression.match(/\b[A-Za-z_]\w*\b/g) ?? []);
  const held = [...names].flatMap((name) => {
    const defined = new RegExp(`\\bconst\\s+${name}\\s*=\\s*([^;]+);`, "g");
    const found = [...before.matchAll(defined)].at(-1);
    return found === undefined ? [] : [found[1]];
  });
  return [expression, ...held].join(" ");
}

/** Whether an answer is disabled by a busy flag, with no hint that keeps it focusable; the
 *  names `notAtWork` gives for it are left out, and a `const` of `text` it names is read too. */
const disabledWhileBusy =
  (notAtWork: (action: string) => readonly string[] = () => [], text = "") =>
  (action: string): boolean => {
    const disabled = valueOf(action, "isDisabled");
    if (disabled === undefined) return false;
    const tip = valueOf(action, "tooltip");
    const read = notAtWork(action).reduce(
      (whole, name) => whole.replace(new RegExp(`\\b${name}\\b`, "g"), ""),
      withConsts(uncovered(disabled, tip), text, text.indexOf(action)),
    );
    return BUSY.test(read) && !alwaysTipped(tip);
  };

/** Every file whose main actions are disabled while busy, with how many. */
function found(): Record<string, number> {
  const counted: Record<string, number> = {};
  const drawn = (name: string) => /\.tsx$/.test(name) && !/\.(test|stories)\.tsx$/.test(name);
  for (const file of sourceFiles(drawn)) {
    const text = withoutComments(readFileSync(join(SRC, file), "utf8"), "ts");
    const many = actions(text).filter(
      disabledWhileBusy((action) => notAtWorkIn(file, action), text),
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
    actions(text).filter(disabledWhileBusy((action) => notAtWorkIn(file, action), text)).length;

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

  it("follows a const the isDisabled expression names, one level down (#9953)", () => {
    const folded = "const ready = name !== '' && !making;\nmain={{ isDisabled: !ready }}";
    expect(busyIn(folded)).toBe(1);
    const split = "const ready = name !== '';\nmain={{ isDisabled: !ready, 'aria-busy': making }}";
    expect(busyIn(split)).toBe(0);
  });

  it("takes a tooltip that is there exactly when the answer is disabled as there", () => {
    const why = "const why = sending ? 'Opening.' : undefined;\n";
    expect(busyIn(`${why}main={{ isDisabled: why !== undefined, tooltip: why }}`)).toBe(0);
    expect(busyIn(`${why}main={{ isDisabled: why !== undefined || none, tooltip: why }}`)).toBe(0);
    expect(busyIn(`${why}main={{ isDisabled: why !== undefined || saving, tooltip: why }}`)).toBe(
      1,
    );
  });

  it("reads each branch of a main or an alternative given by a condition", () => {
    const either =
      "main={opened ? { isDisabled: opening } : { isDisabled: !ready, 'aria-busy': making }}";
    expect(busyIn(either)).toBe(1);
    expect(busyIn("alternative: shown ? { isDisabled: comparing } : undefined,")).toBe(1);
    expect(busyIn("main={a ? { isDisabled: sending } : { isDisabled: saving }}")).toBe(2);
    expect(busyIn("main={make({ isDisabled: busy })}")).toBe(0);
  });

  it("reads the nearest const of a name before the answer, as each dialog of a file has its own", () => {
    const two =
      "const ready = a && !writing;\nmain={{ isDisabled: !ready }}\n" +
      "const ready = b;\nmain={{ isDisabled: !ready, 'aria-busy': writing }}";
    expect(busyIn(two)).toBe(1);
  });
});
