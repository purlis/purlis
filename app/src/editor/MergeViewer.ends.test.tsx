// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * The merge view on files whose lines end in CRLF, in a lone carriage return, or in more than one
 * way: the lines it marks are the lines git says differ, whatever ends them.
 */
import { getChunks } from "@codemirror/merge";
import { EditorView } from "@codemirror/view";
import { cleanup, render } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { gitHunks } from "./gitdiff.testkit";
import type { GitHunk } from "./hunks";
import { MergeViewer } from "./LightEditor";

afterEach(cleanup);

/** The lines of a text as git has them, each with its end. */
const linesOf = (text: string): string[] => text.match(/[^\n]*\n|[^\n]+$/g) ?? [];

/** The numbers of git's lines on one side of `hunks`. */
function gitLines(hunks: readonly GitHunk[], side: "old" | "new"): number[] {
  return hunks.flatMap((hunk) => {
    const [start, lines] =
      side === "old" ? [hunk.oldStart, hunk.oldLines] : [hunk.newStart, hunk.newLines];
    return Array.from({ length: lines }, (_, at) => start + at);
  });
}

/** The numbers of the lines one side of the merge view marks as changed, folded or not. */
function markedIn(view: EditorView, side: "A" | "B"): number[] {
  const { doc } = view.state;
  const out: number[] = [];
  for (const chunk of getChunks(view.state)?.chunks ?? []) {
    const [from, to] = side === "A" ? [chunk.fromA, chunk.toA] : [chunk.fromB, chunk.toB];
    if (from === to) continue;
    const last = doc.lineAt(Math.min(to - 1, doc.length)).number;
    for (let line = doc.lineAt(from).number; line <= last; line++) out.push(line);
  }
  return out;
}

/** The two sides of `base` → `head`, drawn with git's own hunks. */
function draw(base: string, head: string) {
  const hunks = gitHunks(base, head);
  const { container, unmount } = render(
    <MergeViewer path="notes.txt" base={base} head={head} hunks={hunks} />,
  );
  const [a, b] = [...container.querySelectorAll<HTMLElement>(".cm-editor")].map((dom) => {
    const view = EditorView.findFromDOM(dom);
    if (view === null) throw new Error("no view");
    return view;
  });
  return { hunks, container, a, b, unmount };
}

/** What is wrong with the marks of `base` → `head`, or nothing. */
function wrongWith(base: string, head: string): string[] {
  const { hunks, a, b, unmount } = draw(base, head);
  const [ofBase, ofHead] = [linesOf(base), linesOf(head)];
  const [markedA, markedB] = [markedIn(a, "A"), markedIn(b, "B")];
  const wrong: string[] = [];
  const left = (lines: string[], marked: number[]) =>
    lines.filter((_, at) => !marked.includes(at + 1));
  if (JSON.stringify(left(ofBase, markedA)) !== JSON.stringify(left(ofHead, markedB)))
    wrong.push("a line that differs is not marked");
  // Held by their text: of two lines alike side by side, one of them new, either may be marked. The
  // merge view joins two changes with three characters or fewer between them, so a line that short
  // (a `}`) may be marked with its neighbours, as the empty line after a last line end may.
  const past = (lines: string[], marked: number[], git: number[]) => {
    const differ = git.map((line) => lines[line - 1]);
    return marked
      .map((line) => lines[line - 1] ?? "")
      .filter((line) => {
        const at = differ.indexOf(line);
        if (at !== -1) differ.splice(at, 1);
        return at === -1 && line.length > 3;
      });
  };
  const same = [
    ...past(ofBase, markedA, gitLines(hunks, "old")),
    ...past(ofHead, markedB, gitLines(hunks, "new")),
  ];
  if (same.length > 0) wrong.push(`marked and the same: ${JSON.stringify(same)}`);
  unmount();
  return wrong;
}

/** `count` lines, each ended by `end`, with `changed` in place of some. */
const file = (count: number, end: string, changed: Record<number, string> = {}): string =>
  Array.from({ length: count }, (_, at) => (changed[at + 1] ?? `line ${at + 1}`) + end).join("");

const LF = file(60, "\n");
const CRLF = file(60, "\r\n");

const CASES: [string, string, string][] = [
  ["CRLF, a line in the middle", file(200, "\r\n"), file(200, "\r\n", { 100: "changed" })],
  ["CRLF, the last line", CRLF, file(60, "\r\n", { 60: "changed" })],
  ["CRLF, the line before the last", file(200, "\r\n"), file(200, "\r\n", { 199: "changed" })],
  ["CRLF, a line added at the end", CRLF, file(61, "\r\n")],
  ["CRLF, a line removed", CRLF, CRLF.replace("line 40\r\n", "")],
  ["CRLF, no last line end", `${CRLF}end`, `${CRLF}END`],
  ["CRLF, the last line end taken away", CRLF, CRLF.slice(0, -2)],
  ["CRLF to LF, and a line changed", CRLF, file(60, "\n", { 30: "changed" })],
  ["LF to CRLF, and a line changed", LF, file(60, "\r\n", { 30: "changed" })],
  ["the end of one line changed", LF, file(60, "\n", { 40: "line 40\r" })],
  ["mixed ends", CRLF + LF, CRLF + file(60, "\n", { 25: "changed" })],
  ["lone carriage returns above", `a\rb\rc\n${LF}`, `a\rb\rc\n${file(60, "\n", { 50: "x" })}`],
  ["a lone carriage return made a line end", `a\rb\n${LF}`, `a\nb\n${LF}`],
  ["a file of lone carriage returns", file(60, "\r"), file(60, "\r", { 50: "changed" })],
];

describe("the lines the merge view marks, whatever ends them", () => {
  it.each(CASES)("%s: are the lines that differ", (_, base, head) => {
    expect(wrongWith(base, head)).toEqual([]);
  });

  it("are the lines that differ in one column too, as the phone draws them", () => {
    const [base, head] = [CRLF, file(60, "\r\n", { 40: "changed" })];
    const { container } = render(
      <MergeViewer
        path="notes.txt"
        base={base}
        head={head}
        hunks={gitHunks(base, head)}
        oneColumn
      />,
    );
    const said = (what: string) =>
      [...container.querySelectorAll(what)].map((line) => line.textContent);
    expect(said(".cm-changedLine")).toEqual(["changed"]);
    expect(said(".cm-deletedChunk .cm-deletedLine")).toEqual(["line 40"]);
  });

  it("are the lines that differ, in any two texts", () => {
    // A fixed seed (mulberry32), so a failure is the same one each time.
    let seed = 20261231;
    const below = (n: number) => {
      seed = (seed + 0x6d2b79f5) | 0;
      let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
      t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
      return ((t ^ (t >>> 14)) >>> 0) % n;
    };
    const ENDS = ["\n", "\r\n", "\r"];
    const WORDS = ["alpha one", "beta", "", "}", "gamma two", "x"];
    const wrong: object[] = [];
    for (let run = 0; run < 80; run++) {
      const own = ENDS[below(3)];
      const mixed = below(3) === 0;
      const end = () => (mixed ? ENDS[below(3)] : own);
      const was = Array.from({ length: below(25) }, () => WORDS[below(6)] + end());
      const now = was.flatMap((line) => {
        const what = below(10);
        if (what === 0) return [];
        if (what === 1) return [line, WORDS[below(6)] + end()];
        if (what === 2) return [WORDS[below(6)] + end()];
        if (what === 3) return [line.replace(/[\r\n]+$/, "") + ENDS[below(3)]];
        return [line];
      });
      const cut = (lines: string[]) =>
        below(4) === 0 ? lines.join("").replace(/[\r\n]+$/, "") : lines.join("");
      const [base, head] = [cut(was), cut(now)];
      const found = wrongWith(base, head);
      if (found.length > 0) wrong.push({ base, head, found });
    }
    expect(wrong).toEqual([]);
  }, 60_000);
});

describe("another answer, drawn in place", () => {
  const LONG = file(200, "\n");
  const LONG_CRLF = file(200, "\r\n");
  const RETURNS = "a\rb\rc\n";
  const viewer = ([base, head]: [string, string]) => (
    <MergeViewer path="notes.txt" base={base} head={head} hunks={gitHunks(base, head)} />
  );
  /** Each side's text and the lines it marks. */
  const seen = (root: Element) =>
    [...root.querySelectorAll<HTMLElement>(".cm-editor")].map((dom, at) => {
      const view = EditorView.findFromDOM(dom);
      if (view === null) throw new Error("no view");
      return { doc: view.state.doc.toString(), marked: markedIn(view, at === 0 ? "A" : "B") };
    });

  it.each<[string, [string, string], [string, string], number]>([
    [
      "CRLF",
      [LONG_CRLF, file(200, "\r\n", { 20: "a" })],
      [LONG_CRLF, file(200, "\r\n", { 150: "b" })],
      150,
    ],
    [
      "LF, then mixed ends",
      [LONG, file(200, "\n", { 20: "a" })],
      [LONG, file(200, "\n", { 150: "line 150\r" })],
      150,
    ],
    [
      "CRLF, then mixed ends",
      [LONG_CRLF, file(200, "\r\n", { 20: "a" })],
      [LONG_CRLF, LONG_CRLF.replace("line 150\r\n", "line 150\n")],
      150,
    ],
    [
      "lone carriage returns above",
      [LONG, file(200, "\n", { 20: "a" })],
      [RETURNS + LONG, RETURNS + file(200, "\n", { 150: "b" })],
      151,
    ],
  ])("%s: is marked as a view made afresh marks it", (_, first, next, line) => {
    const { container, rerender } = render(viewer(first));
    const kept = container.querySelector(".cm-editor");
    rerender(viewer(next));
    expect(container.querySelector(".cm-editor")).toBe(kept);
    const now = seen(container);
    expect(now).toEqual(seen(render(viewer(next)).container));
    expect(now.map((side) => side.marked)).toEqual([[line], [line]]);
  });
});

describe("a line end that differs", () => {
  it("is drawn with the Inbox's mark, on each line that ends in CRLF", () => {
    const { container } = draw("one\r\ntwo\r\n", "one\ntwo\n");
    const [a, b] = [...container.querySelectorAll(".cm-editor")];
    const drawn = (side: Element) =>
      [...side.querySelectorAll(".cm-line")].map((line) => line.textContent);
    expect(drawn(a)).toEqual(["one\u240D", "two\u240D", ""]);
    expect(drawn(b)).toEqual(["one", "two", ""]);
    expect(a.querySelectorAll(".cm-changedLine")).toHaveLength(2);
    expect(b.querySelectorAll(".cm-changedLine")).toHaveLength(2);
  });

  it("is not drawn where every line of both sides ends the same way", () => {
    const { container } = draw("one\r\ntwo\r\n", "one\r\nTWO\r\n");
    expect(container.textContent).not.toContain("\u240D");
    expect(container.querySelectorAll(".cm-specialChar")).toHaveLength(0);
  });
});
