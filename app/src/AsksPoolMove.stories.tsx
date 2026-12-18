// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A dispatch that names a pool, answered in its ask** (#9677): the ask says the task, the
 * persona, the pool and where it would work, and offers Approve once, Approve and let this chat
 * use the pool, Approve and let its persona in its workspace use it, and Refuse. Nothing is read
 * in another tab.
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
};

function Card() {
  return (
    <div style={{ inlineSize: 420 }}>
      <Inbox
        part="asks"
        plane={PLANE}
        asks={[poolMove]}
        here="runners"
        workspaceOf={() => "runners"}
        workspaceNamed={(key) => key}
        chat={{ session: 8, name: "steward 8", tasks: 1 }}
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
