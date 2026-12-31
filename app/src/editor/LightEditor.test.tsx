// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { onAMac } from "../tabKeys";
import { LightEditor, MergeViewer, opensFindInAFile } from "./LightEditor";
import { gitHunks } from "./gitdiff.testkit";

afterEach(cleanup);

/** The text of each line an editor draws, in order. */
function lines(root: Element): string[] {
  return [...root.querySelectorAll(".cm-line")].map((line) => line.textContent ?? "");
}

describe("the light editor", () => {
  it("draws a file's text, a line to a line", async () => {
    const { container } = render(
      <LightEditor path="src/lib.rs" text={"pub fn one() -> u8 {\n    1\n}\n"} />,
    );

    await waitFor(() => expect(lines(container)).toContain("pub fn one() -> u8 {"));
    expect(lines(container)).toEqual(["pub fn one() -> u8 {", "    1", "}", ""]);
  });

  it("is for reading: the text cannot be typed into", async () => {
    const { container } = render(<LightEditor path="notes.txt" text={"one\n"} />);

    await waitFor(() => expect(container.querySelector(".cm-content")).not.toBeNull());
    expect(container.querySelector(".cm-content")).toHaveAttribute("aria-readonly", "true");
  });

  it("colours a language it ships a grammar for", async () => {
    const { container } = render(<LightEditor path="src/lib.rs" text={"pub fn one() {}\n"} />);

    // The grammar is its own chunk, so the highlighting arrives after the text.
    await waitFor(() =>
      expect(container.querySelectorAll(".cm-line span").length).toBeGreaterThan(0),
    );
  });
});

describe("the merge view", () => {
  it("renders a diff: the base beside the head, with git's changed lines marked", async () => {
    const base = "one\ntwo\nthree\n";
    const head = "one\nTWO\nthree\nfour\n";

    const { container } = render(
      <MergeViewer path="notes.txt" base={base} head={head} hunks={gitHunks(base, head)} />,
    );

    await waitFor(() => expect(container.querySelector(".cm-mergeView")).not.toBeNull());
    const [a, b] = [...container.querySelectorAll(".cm-editor")];
    expect(lines(a)).toEqual(["one", "two", "three", ""]);
    expect(lines(b)).toEqual(["one", "TWO", "three", "four", ""]);
    const changed = (side: Element) =>
      [...side.querySelectorAll(".cm-changedLine")].map((line) => line.textContent);
    expect(changed(a)).toEqual(["two"]);
    expect(changed(b)).toEqual(["TWO", "four"]);
  });

  it("draws what was there over what replaced it, in one column, for a narrow screen", () => {
    const base = "one\ntwo\nthree\n";
    const head = "one\n2\nthree\n";
    render(
      <MergeViewer
        path="notes.txt"
        base={base}
        head={head}
        hunks={gitHunks(base, head)}
        oneColumn
      />,
    );
    const drawn = screen.getAllByRole("textbox");
    expect(drawn).toHaveLength(1);
    expect(drawn[0]).toHaveAccessibleName("notes.txt, what changed");
    const gone = drawn[0].querySelector(".cm-deletedChunk");
    expect(gone).toHaveTextContent("two");
    expect(gone?.nextElementSibling).toHaveTextContent("2");
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("marks nothing git did not report, even where the texts differ", async () => {
    const { container } = render(
      <MergeViewer path="notes.txt" base={"one\n"} head={"two\n"} hunks={[]} />,
    );

    await waitFor(() => expect(container.querySelector(".cm-mergeView")).not.toBeNull());
    expect(container.querySelectorAll(".cm-changedLine")).toHaveLength(0);
  });
});

describe("the merge view given another answer (#11107)", () => {
  // Few enough that a side is drawn whole with nothing folded: past some 36 lines, jsdom's window
  // draws a view made afresh only so far.
  const many = (what: string, count = 12) =>
    Array.from({ length: count }, (_, at) => `${what} ${at + 1}`);
  const file = (...all: string[]) => [...all, ""].join("\n");
  const [above, below] = [many("above"), many("below")];
  const base = file(...above, "old", ...below);
  const head = file(...above, "new", ...below);
  const merged = (from: string, to: string, marks?: { line: number }[]) => (
    <MergeViewer
      path="notes.txt"
      base={from}
      head={to}
      hunks={gitHunks(from, to)}
      marks={marks?.map(({ line }) => ({ line, severity: "error", said: `said of ${line}` }))}
    />
  );
  /** What each side draws, top to bottom: its lines and folds, and which are changed. */
  const drawn = (root: Element) =>
    [...root.querySelectorAll(".cm-editor")].map((side) =>
      [...side.querySelectorAll(".cm-line, .cm-collapsedLines")].map((one) => [
        one.classList.contains("cm-changedLine"),
        one.textContent,
      ]),
    );

  const inside = [...above.slice(0, 5), "in the fold", ...above.slice(5)];
  const answers: [string, string, string][] = [
    ["a longer change", base, file(...above, "new", "and more", ...below)],
    ["a line added inside a fold", base, file(...inside, "new", ...below)],
    ["lines added at the top", base, file("first", "second", ...above, "new", ...below)],
    ["a last line with no newline", base, [...above, "new", ...below, "last"].join("\n")],
    ["the change moved to the end", base, file(...above, "old", ...below, "new")],
    ["a base that moved with the head", file(...inside, "old"), file(...inside, "new")],
    ["every line of it another", base, file(...many("other", 5))],
    ["an emptied head", base, ""],
    ["an empty base", "", head],
  ];

  it.each(answers)("draws %s as a view made afresh does, both ways", (_, from, to) => {
    const kept = render(merged(base, head));
    const view = kept.container.querySelector(".cm-mergeView");
    const afresh = render(merged(from, to));

    kept.rerender(merged(from, to));
    expect(drawn(kept.container)).toEqual(drawn(afresh.container));

    afresh.unmount();
    const first = render(merged(base, head));
    kept.rerender(merged(base, head));
    expect(drawn(kept.container)).toEqual(drawn(first.container));
    expect(kept.container.querySelector(".cm-mergeView")).toBe(view);
  });

  it("keeps a check result on its line, and takes one away", () => {
    const said = (root: Element) =>
      [...root.querySelectorAll<HTMLElement>(".cm-check-mark")]
        .map((mark) => mark.title)
        .filter((title) => title !== "");
    /** How far down the gutter each mark is drawn. */
    const lineMarked = (root: Element) =>
      [...root.querySelectorAll<HTMLElement>(".cm-check-gutter .cm-gutterElement")]
        .filter((one) => one.textContent !== "")
        .map((one) => one.style.marginTop);
    const { container, rerender } = render(merged(base, head, [{ line: 13 }]));
    expect(said(container)).toEqual(["said of 13"]);

    const longer = file("first", ...above, "new", ...below);
    rerender(merged(base, longer, [{ line: 14 }]));
    expect(said(container)).toEqual(["said of 14"]);
    const afresh = render(merged(base, longer, [{ line: 14 }]));
    expect(lineMarked(container)).toEqual(lineMarked(afresh.container));

    rerender(merged(base, file("first", ...above, "new", ...below), []));
    expect(said(container)).toEqual([]);
  });

  const foldsOf = (root: Element) => [
    ...root.querySelectorAll<HTMLElement>(".cm-merge-b .cm-collapsedLines"),
  ];
  const said = (folds: HTMLElement[]) => folds.map((fold) => fold.textContent);

  it("forgets a stretch that was unfolded once its lines are gone", () => {
    const { container, rerender } = render(merged(base, head));
    expect(said(foldsOf(container))).toEqual(["9 unchanged lines", "10 unchanged lines"]);
    fireEvent.click(foldsOf(container)[0]);
    expect(said(foldsOf(container))).toEqual(["10 unchanged lines"]);

    rerender(merged(file("old", ...below), file("new", ...below)));
    expect(said(foldsOf(container))).toEqual(["10 unchanged lines"]);

    rerender(merged(base, head));
    expect(said(foldsOf(container))).toEqual(["9 unchanged lines", "10 unchanged lines"]);
  });

  it("shows the whole of a stretch that an unfolded one became part of", () => {
    const middle = many("middle");
    const from = file(...above, "one", ...middle, "two", ...below);
    const { container, rerender } = render(
      merged(from, file(...above, "ONE", ...middle, "TWO", ...below)),
    );
    expect(foldsOf(container)).toHaveLength(3);
    fireEvent.click(foldsOf(container)[1]);

    // The change between the first two stretches is taken back, so the two are one.
    rerender(merged(from, file(...above, "one", ...middle, "TWO", ...below)));

    expect(said(foldsOf(container))).toEqual(["10 unchanged lines"]);
    const [, after] = container.querySelectorAll(".cm-editor");
    expect(lines(after)).toEqual(expect.arrayContaining(["above 1", "middle 5"]));
  });

  it("stays at its top when it stood there, so a change that comes above is seen", async () => {
    const { rerender } = render(merged(base, head));
    const box = screen.getByTestId("merge-viewer");
    expect(box.scrollTop).toBe(0);

    rerender(merged(base, file("first", "second", ...above, "new", ...below)));
    expect(box.scrollTop).toBe(0);

    // The merge view levels its sides on the next frame, and the place is put back after it.
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    expect(box.scrollTop).toBe(0);
  });

  /** Opens the find bar over the diff and looks for `term`. */
  async function lookFor(container: HTMLElement, term: string) {
    const content = container.querySelector(".cm-content") as HTMLElement;
    const mac = onAMac();
    fireEvent.keyDown(content, { key: "f", metaKey: mac, ctrlKey: !mac });
    await userEvent.type(await screen.findByRole("searchbox", { name: "Find" }), term);
  }

  it("finds what came to the side that held no match", async () => {
    const { container, rerender } = render(merged("one\ntoken\n", "one\n"));
    await lookFor(container, "token");
    expect(screen.getByRole("status")).toHaveTextContent("1 of 1");

    rerender(merged("one\ntoken\n", "one\nanother token\n"));
    await userEvent.click(screen.getByRole("button", { name: "Next match" }));

    expect(screen.getByRole("status")).toHaveTextContent("1 of 2");
  });

  it("finds nothing once the match is gone from both sides", async () => {
    const { container, rerender } = render(merged("one\n", "one\ntoken\n"));
    await lookFor(container, "token");
    expect(screen.getByRole("status")).toHaveTextContent("1 of 1");

    rerender(merged("one\n", "one\nother\n"));
    await userEvent.click(screen.getByRole("button", { name: "Next match" }));

    expect(screen.getByRole("status")).toHaveTextContent("No matches");
  });

  it("finds in the text as it is now, once it changed under the bar", async () => {
    const { container, rerender } = render(merged("one\n", "one\ntwo\n"));
    await lookFor(container, "two");
    expect(screen.getByRole("status")).toHaveTextContent("1 of 1");

    rerender(merged("one\n", "one\nand two\ntwo\n"));
    await userEvent.click(screen.getByRole("button", { name: "Next match" }));

    expect(screen.getByRole("status")).toHaveTextContent("1 of 2");
    const marked = [...container.querySelectorAll(".cm-find-match, .cm-find-match-active")];
    expect(marked.map((one) => one.textContent)).toEqual(["two", "two"]);
  });
});

describe("find in a file (#946)", () => {
  /** Opens the bar from the editor's text, as the key would: ⌘F on a Mac, Ctrl+F elsewhere. */
  async function openFind(container: HTMLElement) {
    await waitFor(() => expect(container.querySelector(".cm-content")).not.toBeNull());
    const content = container.querySelector(".cm-content") as HTMLElement;
    const mac = onAMac();
    fireEvent.keyDown(content, { key: "f", metaKey: mac, ctrlKey: !mac });
    return screen.findByRole("searchbox", { name: "Find" });
  }

  const marks = (root: Element) =>
    [...root.querySelectorAll(".cm-find-match, .cm-find-match-active")].map((one) => [
      one.textContent,
      one.classList.contains("cm-find-match-active"),
    ]);

  it("opens the bar on the key, marks every match in any case, and counts them", async () => {
    const { container } = render(
      <LightEditor path="notes.txt" text={"Alpha beta\nalpha gamma\nALPHA\n"} />,
    );
    const field = await openFind(container);
    expect(screen.getByRole("search", { name: "Find in notes.txt" })).toBeInTheDocument();
    expect(field).toHaveFocus();

    await userEvent.type(field, "alpha");

    expect(screen.getByRole("status")).toHaveTextContent("1 of 3");
    expect(marks(container)).toEqual([
      ["Alpha", true],
      ["alpha", false],
      ["ALPHA", false],
    ]);
  });

  it("moves along on Enter and back on Shift+Enter, round the ends", async () => {
    const { container } = render(<LightEditor path="notes.txt" text={"a x a x a\n"} />);
    const field = await openFind(container);
    await userEvent.type(field, "a");

    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("status")).toHaveTextContent("2 of 3");
    await userEvent.keyboard("{Enter}{Enter}");
    expect(screen.getByRole("status")).toHaveTextContent("1 of 3");
    await userEvent.keyboard("{Shift>}{Enter}{/Shift}");
    expect(screen.getByRole("status")).toHaveTextContent("3 of 3");
  });

  it("says no matches, and leaves nothing marked once it is closed", async () => {
    const { container } = render(<LightEditor path="notes.txt" text={"one two\n"} />);
    const field = await openFind(container);

    await userEvent.type(field, "three");
    expect(screen.getByRole("status")).toHaveTextContent("No matches");
    await userEvent.clear(field);
    await userEvent.type(field, "one");
    expect(marks(container)).toEqual([["one", true]]);

    await userEvent.keyboard("{Escape}");

    expect(screen.queryByRole("search")).toBeNull();
    expect(marks(container)).toEqual([]);
  });

  it("finds in the file as it is drawn now, once the file changed under the bar", async () => {
    const { container, rerender } = render(<LightEditor path="notes.txt" text={"a a\n"} />);
    const field = await openFind(container);
    await userEvent.type(field, "a");
    expect(screen.getByRole("status")).toHaveTextContent("1 of 2");

    rerender(<LightEditor path="notes.txt" text={"a a a\n"} />);
    await waitFor(() => expect(container.querySelector(".cm-line")).toHaveTextContent("a a a"));
    await userEvent.click(screen.getByRole("button", { name: "Next match" }));

    expect(screen.getByRole("status")).toHaveTextContent("1 of 3");
    expect(marks(container)).toHaveLength(3);
  });

  it("finds on both sides of the merge view, the side before first", async () => {
    const base = "one\ntwo\n";
    const head = "one\nTWO two\n";
    const { container } = render(
      <MergeViewer path="notes.txt" base={base} head={head} hunks={gitHunks(base, head)} />,
    );
    const field = await openFind(container);
    expect(
      screen.getByRole("search", { name: "Find in what changed in notes.txt" }),
    ).toBeInTheDocument();

    await userEvent.type(field, "two");

    expect(screen.getByRole("status")).toHaveTextContent("1 of 3");
    const [a, b] = [...container.querySelectorAll(".cm-editor")];
    expect(marks(a)).toEqual([["two", true]]);
    expect(marks(b)).toEqual([
      ["TWO", false],
      ["two", false],
    ]);
  });

  it("unfolds a collapsed unchanged stretch of the merge view that holds the match (#1797)", async () => {
    // Twenty unchanged lines, then one change: the merge view folds the unchanged lines above
    // its three of context, and "needle" is folded away on both sides.
    const same = Array.from({ length: 20 }, (_, at) => (at === 7 ? "needle" : `line ${at + 1}`));
    const base = [...same, "old", ""].join("\n");
    const head = [...same, "new", ""].join("\n");
    const { container } = render(
      <MergeViewer path="notes.txt" base={base} head={head} hunks={gitHunks(base, head)} />,
    );
    await waitFor(() => expect(container.querySelectorAll(".cm-collapsedLines")).toHaveLength(2));
    const [a, b] = [...container.querySelectorAll(".cm-editor")];
    expect(lines(a)).not.toContain("needle");
    const field = await openFind(container);

    await userEvent.type(field, "needle");

    expect(screen.getByRole("status")).toHaveTextContent("1 of 2");
    // Both sides open, so the two still line up, as a click on the fold opens both.
    await waitFor(() => expect(container.querySelectorAll(".cm-collapsedLines")).toHaveLength(0));
    expect(lines(a)).toContain("needle");
    expect(lines(b)).toContain("needle");
    expect(marks(a)).toEqual([["needle", true]]);
    expect(marks(b)).toEqual([["needle", false]]);
  });

  it("opens only the fold that holds the match, at its own place on each side", async () => {
    // A fold above the change (lines 1-16) and one below it (from the change's context on).
    // "zebra" shares no letter with a line above, so no match typed on the way opens that fold.
    const above = Array.from({ length: 20 }, (_, at) => `line ${at + 1}`);
    const below = Array.from({ length: 20 }, (_, at) => (at === 3 ? "zebra" : `tail ${at + 1}`));
    const base = [...above, "old", ...below, ""].join("\n");
    // The change differs in length, so the fold below, which "zebra" opens, starts at another
    // offset on each side: the side after is opened at its own place, not the side before's.
    const head = [...above, "a longer new line", "and one more", ...below, ""].join("\n");
    const { container } = render(
      <MergeViewer path="notes.txt" base={base} head={head} hunks={gitHunks(base, head)} />,
    );
    await waitFor(() => expect(container.querySelectorAll(".cm-collapsedLines")).toHaveLength(4));
    const field = await openFind(container);

    await userEvent.type(field, "zebra");

    await waitFor(() => expect(container.querySelectorAll(".cm-collapsedLines")).toHaveLength(2));
    const [a, b] = [...container.querySelectorAll(".cm-editor")];
    expect(lines(a)).toContain("zebra");
    expect(lines(b)).toContain("zebra");
    expect(lines(a)).not.toContain("line 2");
  });

  it("is opened by ⌘F on a Mac and Ctrl+F elsewhere, never with Shift or Alt", () => {
    const key = (held: Partial<Record<"metaKey" | "ctrlKey" | "shiftKey" | "altKey", boolean>>) =>
      ({
        key: "f",
        metaKey: false,
        ctrlKey: false,
        shiftKey: false,
        altKey: false,
        ...held,
      }) as never;
    expect(opensFindInAFile(key({ metaKey: true }), true)).toBe(true);
    expect(opensFindInAFile(key({ ctrlKey: true }), true)).toBe(false);
    expect(opensFindInAFile(key({ ctrlKey: true }), false)).toBe(true);
    expect(opensFindInAFile(key({ metaKey: true }), false)).toBe(false);
    expect(opensFindInAFile(key({ metaKey: true, shiftKey: true }), true)).toBe(false);
    expect(opensFindInAFile(key({ ctrlKey: true, altKey: true }), false)).toBe(false);
  });
});
