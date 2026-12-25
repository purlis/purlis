// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A process of a chat's its runner ended for want of memory** (#10429): the Notice on the chat's
 * pane with which process, what it used, the chat's share and what the runner has, as purlis ended
 * it and as the kernel did. Drawn in every cell of the theme matrix, light and dark among them.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import type { MemoryEndedShown } from "./bindings";
import { MemoryEndedLine } from "./MemoryEndedNotice";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const PLANE = "/home/op/project";

const RUSTC: MemoryEndedShown = {
  program: "rustc",
  by_the_kernel: false,
  used: "12.0 GB",
  chat_used: "24.0 GB",
  share: "13.0 GB",
  total: "44.0 GB",
  chats: 3,
  times: 1,
};

function Pane({ ended }: { ended: MemoryEndedShown }) {
  return (
    <div style={{ inlineSize: 720 }}>
      <MemoryEndedLine plane={PLANE} session={3} ended={ended} />
    </div>
  );
}

const meta = {
  component: Pane,
  args: { ended: RUSTC },
} satisfies Meta<typeof Pane>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **purlis ended it**: every number, and Tab reaches Dismiss. */
export const EndedByPurlis: Story = {
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/running out of memory/);
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Dismiss" }),
      "Tab reaches Dismiss",
    );
    expectFocusInSight();
  },
};

/** **The kernel ended it**, as the runner had none left. */
export const EndedByTheKernel: Story = {
  args: { ended: { ...RUSTC, by_the_kernel: true } },
  play: async ({ canvas }) => {
    await expect(await canvas.findByText(/The kernel ended/)).toBeVisible();
  },
};
