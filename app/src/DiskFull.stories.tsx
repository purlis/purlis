// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A task whose disk is almost full** (#9010): the Notice on its pane, with the core's line and
 * Dismiss, and the mark its row in the Chats list wears. Drawn in every cell of the theme matrix.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import type { DiskFullShown } from "./bindings";
import { DiskFullIcon, DiskFullLine } from "./DiskFull";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const FULL: DiskFullShown = {
  said: "The disk this task works on is almost full: 1 GB free. Its commands may fail.",
  at: "2026-12-27T20:00:00Z",
};

function Task({ full }: { full: DiskFullShown }) {
  return (
    <div style={{ inlineSize: 720 }}>
      <DiskFullLine plane="/home/op/project" session={3} full={full} />
      <p className="ui-text-body">
        check prod <DiskFullIcon full={full} />
      </p>
    </div>
  );
}

const meta = {
  component: Task,
  args: { full: FULL },
} satisfies Meta<typeof Task>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Told, on its pane and its row**: Tab reaches Dismiss. */
export const AlmostFull: Story = {
  play: async ({ canvas, userEvent }) => {
    await expect(await canvas.findByRole("img", { name: FULL.said })).toBeVisible();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Dismiss" }),
      "Tab reaches Dismiss",
    );
    expectFocusInSight();
  },
};
