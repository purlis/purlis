// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A dispatch that names a pool, answered in its ask** (#9677, #9922): the ask says the task,
 * the persona, the pool and where it would work, holds the brief whole in a fold, and offers
 * Approve once, Approve and let this chat use the pool, Approve and let its persona in its
 * workspace use it, and Refuse. Nothing is read in another tab, however long the brief.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import type { Shown } from "./bindings";
import { Inbox } from "./Inbox";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const PLANE = "/stories/asks-pool-move";

const poolMove: Shown = {
  session: 8,
  ask: "runner-dispatch:3",
  says: "Asks to start the task 'check prod' as devops on pool builds (works in runners, on profile work): look at the cluster",
  options: [
    { id: "approve", label: "Approve", allows: true },
    { id: "approve-chat", label: "Approve, and let this chat use pool builds", allows: true },
    {
      id: "approve-persona",
      label: "Approve, and let steward in runners use pool builds",
      allows: true,
    },
    { id: "refuse", label: "Refuse", allows: false },
  ],
  source: "pool-move",
  chain: ["steward 8"],
  answer: { via: "runner-dispatch", id: 3 },
  since: Math.floor(Date.now() / 1000) - 60,
  dispatch: {
    brief:
      "Look at the cluster's nodes and say which ones are short of memory.\n" +
      "Check each deployment's limits against what it used this week.\n" +
      "Report the three that need a change first, with the numbers.",
  },
};

/** **A dispatch a chat on a pool's runner asked for** (#9922): Approve and Refuse, no keep. */
const fromARunner: Shown = {
  session: 9,
  ask: "runner-dispatch:4",
  says: "Asks, from pool builds, to start the task 'check prod' as devops: look at the cluster",
  options: [
    { id: "approve", label: "Approve", allows: true },
    { id: "refuse", label: "Refuse", allows: false },
  ],
  source: "runner-dispatch",
  chain: ["devops 9"],
  answer: { via: "runner-dispatch", id: 4 },
  since: Math.floor(Date.now() / 1000) - 60,
  dispatch: { brief: "look at the cluster" },
};

function Card({ ask = poolMove }: { ask?: Shown }) {
  return (
    <div style={{ inlineSize: 420 }}>
      <Inbox
        part="asks"
        plane={PLANE}
        asks={[ask]}
        here="runners"
        workspaceOf={() => "runners"}
        workspaceNamed={(key) => key}
        chat={{ session: ask.session, name: ask.chain[0] ?? "", tasks: 1 }}
        askedBy={() => undefined}
        oneWorkspace
        onGo={() => {}}
        onLeave={() => {}}
      />
    </div>
  );
}

const meta = { component: Card } satisfies Meta<typeof Card>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Its four answers are in the ask, reachable by keyboard, and Approve does not need a page. */
export const AnsweredInItsAsk: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText(/on pool builds \(works in runners/)).toBeInTheDocument();
    await expect(canvas.queryByRole("button", { name: "Open" })).toBeNull();
    for (const name of [
      "Approve",
      "Approve, and let this chat use pool builds",
      "Approve, and let steward in runners use pool builds",
      "Refuse",
    ]) {
      await expect(canvas.getByRole("button", { name })).toBeInTheDocument();
    }
    // The scope switch and the list come first in the tab order: Tab on until the row's own
    // Approve has the keyboard.
    const approve = () => canvas.getByRole("button", { name: "Approve" });
    for (let step = 0; step < 8 && document.activeElement !== approve(); step++) {
      await userEvent.tab();
    }
    await untilFocused(approve, "Tab reaches Approve");
    expectFocusInSight();
  },
};

/** **Its brief is in the card, folded** (#9922): Tab reaches the fold, Enter opens it, and the
 *  whole brief is read there before Approve. */
export const BriefOpened: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const fold = () => canvas.getByRole("button", { name: "Brief" });
    await expect(fold()).toHaveAttribute("aria-expanded", "false");
    for (let step = 0; step < 8 && document.activeElement !== fold(); step++) {
      await userEvent.tab();
    }
    await untilFocused(fold, "Tab reaches the brief's fold");
    await userEvent.keyboard("{Enter}");
    await expect(fold()).toHaveAttribute("aria-expanded", "true");
    await expect(canvas.getByText(/Report the three that need a change first/)).toBeVisible();
    expectFocusInSight();
  },
};

/** **A runner's dispatch is approved or refused in its card too** (#9922): no keep, no Open. */
export const FromARunner: Story = {
  args: { ask: fromARunner },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.queryByRole("button", { name: "Open" })).toBeNull();
    await expect(canvas.getByRole("button", { name: "Refuse" })).toBeInTheDocument();
    const approve = () => canvas.getByRole("button", { name: "Approve" });
    for (let step = 0; step < 8 && document.activeElement !== approve(); step++) {
      await userEvent.tab();
    }
    await untilFocused(approve, "Tab reaches Approve");
    expectFocusInSight();
  },
};
