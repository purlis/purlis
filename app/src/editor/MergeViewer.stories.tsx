// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A diff, drawn in every built-in** (#4424): the merge view's line washes and word washes under
 * real syntax colours, so a picture shows whether a changed word still reads and still stands out
 * from its line, and axe holds every word of it at 4.5:1 in every cell (#3796): a changed file
 * and a new one.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, waitFor } from "storybook/test";
import { untilFocused } from "../stories.testkit";
import { Button } from "../ui/button/Button";
import { MergeViewer } from "./LightEditor";

const BASE = `// The wash marks a word.
export interface Line { alpha: number }
const first = { tone: "soft", depth: 1 };
function drawn(line: Line): number {
  return line.alpha;
}
`;

const HEAD = `// The wash marks a changed word.
export type Line = { weight: number }
let first = { shade: "firm", depth: 2 };
function painted(line: Line): string {
  return line.weight.toString();
}
`;

const HUNKS = [{ oldStart: 1, oldLines: 6, newStart: 1, newLines: 6 }];

/** Its chunk loads on a busy runner: longer than `waitFor`'s second. */
const GRAMMAR_ARRIVES = { timeout: 10_000 };

const meta = {
  component: MergeViewer,
  args: { path: "wash.ts", base: BASE, head: HEAD, hunks: HUNKS },
  decorators: [
    (Story) => (
      <div style={{ width: 860, height: 220 }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof MergeViewer>;

export default meta;
type Story = StoryObj<typeof meta>;

export const WordsChanged: Story = {
  play: async ({ canvasElement }) => {
    // The grammar arrives after the first draw: wait until the comment takes its own colour.
    await waitFor(() => {
      const code = canvasElement.querySelector<HTMLElement>(".cm-merge-b .cm-content");
      const spans = canvasElement.querySelectorAll<HTMLElement>(".cm-merge-b .cm-line span");
      const word = [...spans].filter((span) => span.textContent?.includes("changed")).at(-1);
      if (!code || !word) throw new Error("the merge view has not drawn its changed comment");
      expect(getComputedStyle(word).color).not.toBe(getComputedStyle(code).color);
    }, GRAMMAR_ARRIVES);
    expect(canvasElement.querySelector(".cm-changedText")).not.toBeNull();
    // Each side is reached from the keyboard.
    const side = (name: string) => () =>
      canvasElement.querySelector<HTMLElement>(`[aria-label="${name}"]`);
    await userEvent.tab();
    await untilFocused(side("wash.ts, before"), "the side before the change");
    await userEvent.tab();
    await untilFocused(side("wash.ts, after"), "the side after the change");
  },
};

const numbered = (what: string, count: number) =>
  Array.from({ length: count }, (_, at) => `${what} ${at + 1}`);
const ABOVE = numbered("above", 30);
const BELOW = numbered("below", 60);
const lines = (...all: string[]) => [...all, ""].join("\n");
/** Longer than the box, with one change: what a person reads as its branch moves. */
const READ = {
  path: "notes.txt",
  base: lines(...ABOVE, "old", ...BELOW),
  head: lines(...ABOVE, "new", ...BELOW),
  hunks: [{ oldStart: 31, oldLines: 1, newStart: 31, newLines: 1 }],
};
/** The branch as it moved: five lines more at the top, and the change longer by two. */
const MOVED = {
  ...READ,
  head: lines(...numbered("added", 5), ...ABOVE, "new", "newer", "newest", ...BELOW),
  hunks: [
    { oldStart: 0, oldLines: 0, newStart: 1, newLines: 5 },
    { oldStart: 31, oldLines: 1, newStart: 36, newLines: 3 },
  ],
};

/**
 * **Its branch moves while it is read** (#11107): the line at the top of the box stays where it is
 * on both sides, and the stretch unfolded stays open. No picture: it is of where a line is before
 * and after, which the play measures.
 */
export const BranchMoves: Story = {
  args: READ,
  parameters: { screenshot: false },
  render: function Moving(args) {
    const [moved, setMoved] = useState(false);
    return (
      <>
        <Button size="sm" onPress={() => setMoved(true)}>
          Move the branch
        </Button>
        <div style={{ display: "flex", height: 180 }}>
          <MergeViewer {...args} {...(moved ? MOVED : {})} />
        </div>
      </>
    );
  },
  play: async ({ canvas, canvasElement }) => {
    const side = (name: "a" | "b") => {
      const found = canvasElement.querySelector<HTMLElement>(`.cm-merge-${name}`);
      if (!found) throw new Error("the merge view is not drawn");
      return found;
    };
    const lineOf = (name: "a" | "b", text: string) => {
      const found = [...side(name).querySelectorAll(".cm-line")].find(
        (line) => line.textContent === text,
      );
      if (!found) throw new Error(`"${text}" is not drawn`);
      return found.getBoundingClientRect().top;
    };
    const folds = () => side("b").querySelectorAll<HTMLElement>(".cm-collapsedLines");
    await waitFor(() => expect(folds()).toHaveLength(2));
    // The stretch below the change, unfolded as a person unfolds it.
    await userEvent.click(folds()[1]);
    await waitFor(() => expect(folds()).toHaveLength(1));
    const box = canvas.getByTestId("merge-viewer");
    box.scrollTop = lineOf("b", "below 8") - box.getBoundingClientRect().top;
    await waitFor(() => expect(box.scrollTop).toBeGreaterThan(0));
    await waitFor(() =>
      expect(Math.abs(lineOf("b", "below 8") - box.getBoundingClientRect().top)).toBeLessThan(2),
    );
    const [view, was] = [side("b"), lineOf("b", "below 8")];

    await userEvent.click(canvas.getByRole("button", { name: "Move the branch" }));

    // What came is above the box, so the line read says it only by its number: 39 before, 46 now.
    await waitFor(() => {
      expect(Math.abs(lineOf("b", "below 8") - was)).toBeLessThan(2);
      expect(Math.abs(lineOf("a", "below 8") - was)).toBeLessThan(2);
      const numbers = [...side("b").querySelectorAll(".cm-lineNumbers .cm-gutterElement")];
      expect(numbers.map((one) => one.textContent)).toContain("46");
    });
    expect(side("b")).toBe(view);
    box.scrollTop = 0;
    // The lines above the change stay folded; those below it stay open.
    await waitFor(() => expect(folds()).toHaveLength(1));
  },
};

/**
 * **Its branch moves while the box stands at its very top** (#11107): it stays at the top, so the
 * lines that come above the first one are seen. No picture, as for {@link BranchMoves}.
 */
export const BranchMovesAtTheTop: Story = {
  ...BranchMoves,
  play: async ({ canvas, canvasElement }) => {
    const box = canvas.getByTestId("merge-viewer");
    const first = () => canvasElement.querySelector(".cm-merge-b .cm-line")?.textContent;
    await waitFor(() => expect(box.scrollHeight).toBeGreaterThan(box.clientHeight));
    expect(box.scrollTop).toBe(0);

    await userEvent.click(canvas.getByRole("button", { name: "Move the branch" }));

    await waitFor(() => expect(first()).toBe("added 1"));
    // Two frames on, once the merge view has levelled its sides and the place was put back.
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
    expect(box.scrollTop).toBe(0);
  },
};

/** **A new file** (#3796): every line inserted, on the after side alone, held to axe like a change. */
export const NewFile: Story = {
  args: {
    path: "notes.md",
    base: "",
    head: `# Release checklist

1. Run the tests.
2. Write the changelog entry, then \`npm run fold\`.

> Ask before a release on a Friday.
`,
    hunks: [{ oldStart: 0, oldLines: 0, newStart: 1, newLines: 6 }],
  },
  play: async ({ canvasElement }) => {
    // The grammar arrives after the first draw: wait until a word takes a syntax colour.
    await waitFor(() => {
      const code = canvasElement.querySelector<HTMLElement>(".cm-merge-b .cm-content");
      if (!code) throw new Error("the merge view has not drawn the new file");
      const plain = getComputedStyle(code).color;
      const spans = canvasElement.querySelectorAll<HTMLElement>(".cm-merge-b .cm-line span");
      const coloured = [...spans].some((span) => getComputedStyle(span).color !== plain);
      expect(coloured, "a word in a syntax colour").toBe(true);
    }, GRAMMAR_ARRIVES);
    const side = (name: string) => () =>
      canvasElement.querySelector<HTMLElement>(`[aria-label="${name}"]`);
    await userEvent.tab();
    await untilFocused(side("notes.md, before"), "the empty side before the file");
    await userEvent.tab();
    await untilFocused(side("notes.md, after"), "the new file");
  },
};
