// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Where Asks stands after an answer** (#11224, #1700): its list is longer than its pane and
 * scrolled, and an ask answered on its row leaves it. Answered by the pointer, the keyboard goes
 * to the first row and the pane does not scroll, so no other ask's answer comes under the hand
 * by a scroll; answered by a key, the row the keyboard goes to is in sight.
 */
import { mockIPC } from "@tauri-apps/api/mocks";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { useState } from "react";
import { expect, userEvent, waitFor, within } from "storybook/test";
import type { Shown } from "./bindings";
import { Inbox } from "./Inbox";
import {
  expectFocusInSight,
  pressWithTheEnginesPointer,
  scrollIntoItsPane,
  untilFocused,
} from "./stories.testkit";

/** How many asks wait: several times what the pane holds. */
const WAITING = 12;

/** How long the pane is watched after an answer: past the settle guard's hold. */
const WATCHED_MS = 2_000;

const permission = (session: number): Shown => ({
  session,
  ask: `ask-${session}`,
  says: `Run cargo test --package part-${session}`,
  options: [
    { id: "allow", label: "Allow", allows: true },
    { id: "deny", label: "Deny", allows: false },
  ],
  source: "permission",
  chain: [`steward ${session}`],
  answer: { via: "hook" },
});

/** Asks in a pane as the window's side draws it, each leaving the list once it is answered. */
function AsksInAPane() {
  const [asks, setAsks] = useState(() =>
    Array.from({ length: WAITING }, (_, at) => permission(at + 1)),
  );
  return (
    <div
      className="region-view"
      style={{ display: "flex", flexDirection: "column", inlineSize: 420, blockSize: 400 }}
    >
      <Inbox
        plane="/plane"
        part="asks"
        asks={asks}
        onGo={() => {}}
        onLeave={() => {}}
        onAnswered={(ask) => setAsks((was) => was.filter((one) => one.ask !== ask.ask))}
      />
    </div>
  );
}

const meta = {
  component: AsksInAPane,
  // No picture: what is held here is where things stand over time, and a row's look is
  // `InboxDecision.stories.tsx`'s.
  parameters: { screenshot: false },
  beforeEach: () => mockIPC(() => null),
} satisfies Meta<typeof AsksInAPane>;

export default meta;
type Story = StoryObj<typeof meta>;

/** The pane, once the list family has drawn its rows, a commit after the story's own. */
async function paneDrawn(canvasElement: HTMLElement): Promise<HTMLElement> {
  await waitFor(() => expect(rowOfAsk(canvasElement, WAITING)()).not.toBeNull());
  const pane = canvasElement.querySelector<HTMLElement>(".region-view > .inbox");
  if (pane === null) throw new Error("the story drew no pane");
  return pane;
}

const denyOf = (canvasElement: HTMLElement, session: number) =>
  within(
    within(canvasElement).getByRole("group", { name: `Answers to steward ${session}` }),
  ).getByRole("button", { name: "Deny" });

const rowOfAsk = (canvasElement: HTMLElement, session: number) => () =>
  canvasElement.querySelector<HTMLElement>(`[data-session="${session}"] [role="row"].inbox-ask`);

/** Every place the pane was scrolled to, each once in turn, in the {@link WATCHED_MS} from now. */
async function placesOf(pane: HTMLElement): Promise<number[]> {
  const places = [pane.scrollTop];
  const until = performance.now() + WATCHED_MS;
  while (performance.now() < until) {
    await new Promise(requestAnimationFrame);
    if (pane.scrollTop !== places.at(-1)) places.push(pane.scrollTop);
  }
  return places;
}

/** Ask `session`'s Deny pressed by the pointer. */
async function denyByPointer(canvasElement: HTMLElement, session: number) {
  const deny = denyOf(canvasElement, session);
  // Storybook's own page has no engine's pointer to press with.
  if (!(await pressWithTheEnginesPointer(deny))) await userEvent.click(deny);
}

/** **Answered by the pointer in the middle of the list, the pane does not scroll**. */
export const AnAnswerByThePointer: Story = {
  play: async ({ canvasElement }) => {
    const pane = await paneDrawn(canvasElement);
    scrollIntoItsPane(denyOf(canvasElement, 6));
    const before = pane.scrollTop;
    await expect(before).toBeGreaterThan(200);
    const above = rowOfAsk(canvasElement, 5);
    const stood = above()?.getBoundingClientRect().top;
    await expect(stood).toBeDefined();

    await denyByPointer(canvasElement, 6);
    await waitFor(() => expect(rowOfAsk(canvasElement, 6)()).toBeNull());

    await expect(await placesOf(pane)).toEqual([before]);
    await expect(above()?.getBoundingClientRect().top).toBe(stood);
    await untilFocused(rowOfAsk(canvasElement, 1), "the keyboard goes to the first ask");
  },
};

/** **The last ask of the list, answered by the pointer**: the pane, at its end, goes up by what
 *  went, and no further. */
export const TheLastAskByThePointer: Story = {
  play: async ({ canvasElement }) => {
    const pane = await paneDrawn(canvasElement);
    pane.scrollTop = pane.scrollHeight;
    await denyByPointer(canvasElement, WAITING);
    await waitFor(() => expect(rowOfAsk(canvasElement, WAITING)()).toBeNull());

    const end = pane.scrollHeight - pane.clientHeight;
    await expect(end).toBeGreaterThan(200);
    for (const place of await placesOf(pane)) await expect(Math.abs(place - end)).toBeLessThan(1);
    await untilFocused(rowOfAsk(canvasElement, 1), "the keyboard goes to the first ask");
  },
};

/** **Answered by a key, the row the keyboard goes to is in sight**. */
export const AnAnswerByAKey: Story = {
  play: async ({ canvasElement }) => {
    await paneDrawn(canvasElement);
    const deny = denyOf(canvasElement, 6);
    scrollIntoItsPane(deny);
    deny.focus({ preventScroll: true });
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(rowOfAsk(canvasElement, 6)()).toBeNull());
    await untilFocused(rowOfAsk(canvasElement, 1), "the keyboard goes to the first ask");
    expectFocusInSight();
  },
};

/** **The last ask of the list, answered by a key**: the same. */
export const TheLastAskByAKey: Story = {
  play: async ({ canvasElement }) => {
    const pane = await paneDrawn(canvasElement);
    pane.scrollTop = pane.scrollHeight;
    denyOf(canvasElement, WAITING).focus({ preventScroll: true });
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(rowOfAsk(canvasElement, WAITING)()).toBeNull());
    await untilFocused(rowOfAsk(canvasElement, 1), "the keyboard goes to the first ask");
    expectFocusInSight();
  },
};
