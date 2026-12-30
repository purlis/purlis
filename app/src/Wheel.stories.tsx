// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The wheel scrolls what it is over, wherever the pointer rests in it** (#10940): over a name
 * cut short, over a code box that only scrolls sideways, and at a list's end, where the box around
 * the list stays where it is. Turned with the engine's own wheel, in the window's built
 * stylesheet: which box takes a wheel is the engine's to say, and nothing a script dispatches asks
 * it.
 *
 * What stands around the list is a box that scrolls, and not the page: **the page itself is not
 * proven in WebKit**, where the wheel moved no story's page. `overscroll.test.ts` holds its rule.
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
const AROUND = "The box around the list";
const NAMES = [CUT, ...Array.from({ length: 20 }, (_, at) => `Chat ${at + 2}`), LAST];
const CHANGED = `+ run: ${"node tools/story-baselines.mjs check --every-cell ".repeat(6)}`;

/** A list that scrolls in a box that scrolls: a code box, then rows, the first cut short. */
function InABox() {
  return (
    <div
      className="panel-rows"
      data-testid="around"
      style={{ inlineSize: "18rem", blockSize: "22rem", maxBlockSize: "none" }}
    >
      <div style={{ blockSize: "44rem" }}>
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
        <p>{AROUND}</p>
      </div>
    </div>
  );
}

const meta = {
  component: InABox,
  parameters: { screenshot: false },
} satisfies Meta<typeof InABox>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Over a cut name, the wheel scrolls the list.** */
export const OverACutName: Story = {
  play: async ({ canvas }) => {
    const list = canvas.getByTestId("scroller");
    const name = await canvas.findByText(CUT);
    // What makes it a box that could keep the wheel: it hides words it has no room for.
    await expect(getComputedStyle(name).overflowX).toBe("hidden");
    await expect(name.scrollWidth).toBeGreaterThan(name.clientWidth);
    if (!(await turnTheEnginesWheel(name, { y: 40 }))) return;
    await waitFor(() => expect(list.scrollTop).toBeGreaterThan(0));
    await expect(canvas.getByTestId("around").scrollTop).toBe(0);
  },
};

/** **Over a code box in a list**, up and down scrolls the list, and sideways the box. */
export const OverACodeBox: Story = {
  play: async ({ canvas }) => {
    const list = canvas.getByTestId("scroller");
    await canvas.findByText(LAST);
    const code = canvas.getByText(/story-baselines/).closest("pre");
    if (code === null) throw new Error("the changed lines are in no code box");
    await expect(code.scrollWidth).toBeGreaterThan(code.clientWidth);
    await expect(code.scrollHeight).toBeLessThanOrEqual(code.clientHeight + 1);
    if (!(await turnTheEnginesWheel(code, { x: 40 }))) return;
    await waitFor(() => expect(code.scrollLeft).toBeGreaterThan(0));
    await expect(list.scrollTop).toBe(0);
    await turnTheEnginesWheel(code, { y: 40 });
    await waitFor(() => expect(list.scrollTop).toBeGreaterThan(0));
    await expect(canvas.getByTestId("around").scrollTop).toBe(0);
  },
};

/**
 * **At a list's end the wheel stops there**: the box around the list does not move. That box is
 * turned first, over its own words, to show that it can.
 */
export const AtAListsEnd: Story = {
  play: async ({ canvas }) => {
    const list = canvas.getByTestId("scroller");
    const around = canvas.getByTestId("around");
    const last = await canvas.findByText(LAST);
    if (!(await turnTheEnginesWheel(canvas.getByText(AROUND), { y: 40 }))) return;
    await waitFor(() => expect(around.scrollTop).toBeGreaterThan(0));
    await expect(list.scrollTop).toBe(0);
    // Long enough for that turn to be over, so the next is one of its own.
    await new Promise((done) => setTimeout(done, HAVING_SCROLLED_MS));
    around.scrollTop = 0;
    list.scrollTop = list.scrollHeight;
    const end = list.scrollTop;
    await expect(end).toBeGreaterThan(0);
    await turnTheEnginesWheel(last, { y: 40 });
    await new Promise((done) => setTimeout(done, HAVING_SCROLLED_MS));
    await expect(around.scrollTop).toBe(0);
    await expect(list.scrollTop).toBe(end);
  },
};
