// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The wheel scrolls what it is over, wherever the pointer rests in it** (#10940): over a name
 * cut short, over a code box that only scrolls sideways, and at a list's end, where the window
 * stays where it is. Turned with the engine's own wheel, in the window's built stylesheet: which
 * box takes a wheel is the engine's to say, and nothing a script dispatches asks it.
 *
 * What a machine cannot see here is the bounce itself: no wheel a test turns has a trackpad's
 * phases, and only macOS draws one. `overscroll.test.ts` holds the rule that stops it.
 *
 * No pictures: nothing here is a look of its own.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor } from "storybook/test";
import { CodeBlock } from "./ui/code/CodeBlock";
import { ListBox, ListOption } from "./ui/list/List";
import { RowLabel } from "./ui/list/Row";
import { turnTheEnginesWheel } from "./stories.testkit";

/** Long enough for an engine to have scrolled, where the check is that nothing did. */
const HAVING_SCROLLED_MS = 500;

const CUT = "A chat whose name is far too long for the room its row has to say it in";
const LAST = "The last chat";
const NAMES = [CUT, ...Array.from({ length: 20 }, (_, at) => `Chat ${at + 2}`), LAST];
const CHANGED = `+ run: ${"node tools/story-baselines.mjs check --every-cell ".repeat(6)}`;

/** A list that scrolls in a page taller than the window: a code box, then rows, the first cut. */
function InAPage() {
  return (
    <div style={{ inlineSize: "18rem", blockSize: "200vh" }}>
      <div className="panel-rows" data-testid="scroller">
        <CodeBlock label="Changed lines" text={CHANGED} />
        <ListBox aria-label="Chats" selectionMode="single">
          {NAMES.map((name) => (
            <ListOption key={name} id={name} textValue={name}>
              <RowLabel>{name}</RowLabel>
            </ListOption>
          ))}
        </ListBox>
      </div>
      <p data-testid="page">The page under the list</p>
    </div>
  );
}

const meta = {
  component: InAPage,
  parameters: { screenshot: false },
} satisfies Meta<typeof InAPage>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Over a cut name, the wheel scrolls the list.** */
export const OverACutName: Story = {
  play: async ({ canvas }) => {
    const list = canvas.getByTestId("scroller");
    const name = canvas.getByText(CUT);
    // What makes it a box that could keep the wheel: it hides words it has no room for.
    await expect(getComputedStyle(name).overflowX).toBe("hidden");
    await expect(name.scrollWidth).toBeGreaterThan(name.clientWidth);
    if (!(await turnTheEnginesWheel(name, { y: 40 }))) return;
    await waitFor(() => expect(list.scrollTop).toBeGreaterThan(0));
    await expect(window.scrollY).toBe(0);
  },
};

/** **Over a code box in a list**, up and down scrolls the list, and sideways the box. */
export const OverACodeBox: Story = {
  play: async ({ canvas }) => {
    const list = canvas.getByTestId("scroller");
    const code = canvas.getByText(/story-baselines/).closest("pre");
    if (code === null) throw new Error("the changed lines are in no code box");
    await expect(code.scrollWidth).toBeGreaterThan(code.clientWidth);
    await expect(code.scrollHeight).toBeLessThanOrEqual(code.clientHeight + 1);
    if (!(await turnTheEnginesWheel(code, { x: 40 }))) return;
    await waitFor(() => expect(code.scrollLeft).toBeGreaterThan(0));
    await expect(list.scrollTop).toBe(0);
    await turnTheEnginesWheel(code, { y: 40 });
    await waitFor(() => expect(list.scrollTop).toBeGreaterThan(0));
    await expect(window.scrollY).toBe(0);
  },
};

/**
 * **At a list's end the wheel stops there**: the page around it, the window, does not move. The
 * page is turned first, to show that it can: turned last, WebKit left it where it was.
 */
export const AtAListsEnd: Story = {
  play: async ({ canvas }) => {
    const list = canvas.getByTestId("scroller");
    if (!(await turnTheEnginesWheel(canvas.getByTestId("page"), { y: 40 }))) return;
    await waitFor(() =>
      expect(
        window.scrollY,
        `the wheel moves the page, ${document.documentElement.scrollHeight} px in a window of ${window.innerHeight}`,
      ).toBeGreaterThan(0),
    );
    await expect(list.scrollTop).toBe(0);
    // Long enough for that turn to be over, so the next is one of its own.
    await new Promise((done) => setTimeout(done, HAVING_SCROLLED_MS));
    window.scrollTo(0, 0);
    list.scrollTop = list.scrollHeight;
    const end = list.scrollTop;
    await expect(end).toBeGreaterThan(0);
    await turnTheEnginesWheel(canvas.getByText(LAST), { y: 40 });
    await new Promise((done) => setTimeout(done, HAVING_SCROLLED_MS));
    await expect(window.scrollY).toBe(0);
    await expect(list.scrollTop).toBe(end);
  },
};
