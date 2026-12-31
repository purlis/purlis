// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A persona's Allow in Asks, where its earlier answers were lost** (#10281, ADR 0067 as amended
 * 2026-12-23): the row opens with why it is back, in the app's own words, and is read whole
 * before its Allow.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import type { Shown } from "./bindings";
import { Inbox } from "./Inbox";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

/** steward's row as the core lists it: `asking::consents` tests that it says this, word for word. */
const LOST: Shown = {
  session: 0,
  ask: "persona-allow:steward",
  says:
    "purlis could not read your earlier answers about this project's personas on this machine, " +
    "any refusals included. steward's tools wait for your Allow on this machine: until then " +
    "chats as steward get none of them. Allowed, they run gh with token from vault devops as " +
    "GH_TOKEN env.",
  options: [
    { id: "allow", label: "Allow for steward chats", allows: true },
    { id: "not-now", label: "Not now", allows: false },
  ],
  source: "persona-allow",
  chain: ["steward"],
  answer: {
    via: "persona-allow",
    persona: "steward",
    digest: "steward-digest",
    waits: ["gh-line"],
  },
};

function TheAsks({ ask }: { ask: Shown }) {
  return (
    <div style={{ inlineSize: 420 }}>
      <Inbox
        part="asks"
        plane="/stories/persona-allow"
        asks={[ask]}
        onGo={() => {}}
        onLeave={() => {}}
      />
    </div>
  );
}

const meta = { component: TheAsks } satisfies Meta<typeof TheAsks>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Its earlier answers could not be read**: said first, and Tab reaches Allow and Not now. */
export const EarlierAnswersLost: Story = {
  args: { ask: LOST },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(
      await canvas.findByText(
        /^purlis could not read your earlier answers .* any refusals included\./,
      ),
    ).toBeVisible();
    const allow = () => canvas.getByRole("button", { name: "Allow for steward chats" });
    for (let step = 0; step < 8 && document.activeElement !== allow(); step++) {
      await userEvent.tab();
    }
    await untilFocused(allow, "Tab reaches Allow");
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Not now" }),
      "Tab goes on to Not now",
    );
    expectFocusInSight();
  },
};
