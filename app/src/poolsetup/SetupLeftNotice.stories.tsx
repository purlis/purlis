// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The setup Add a pool replaced** (#9952): a half-typed one this window's Add dropped, and one
 * open here when Add was pressed in another window, with no pool made and with one that stays.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { expectFocusInSight } from "../stories.testkit";
import { SetupLeftNotice } from "./SetupLeftNotice";

const meta = {
  component: SetupLeftNotice,
  args: { left: { pool: null, name: "builds", kind: "docker", elsewhere: false } },
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 720 }} className="pool-setup-page">
        <Story />
      </div>
    ),
  ],
  // Tab reaches Dismiss, its one control, and leaves it. What a press does is
  // `AddAnotherPool.test.tsx`'s: the notice goes, and a story pictures it standing.
  play: async ({ canvasElement, userEvent }) => {
    const dismiss = within(canvasElement).getByRole("button", { name: "Dismiss" });
    await userEvent.tab();
    await expect(dismiss).toHaveFocus();
    await expectFocusInSight();
    await userEvent.tab();
    await expect(dismiss).not.toHaveFocus();
  },
} satisfies Meta<typeof SetupLeftNotice>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Add dropped a setup with a name typed and Docker chosen. */
export const AHalfTypedSetupWasDropped: Story = {};

/** Add in another window, while this one's setup had made no pool. */
export const StartedOverInAnotherWindow: Story = {
  args: { left: { pool: null, name: null, kind: "cluster", elsewhere: true } },
};

/** Add in another window, while this one's setup was on a pool, which stays. */
export const StartedOverWithItsPoolKept: Story = {
  args: { left: { pool: "dev-box", name: null, kind: "docker", elsewhere: true } },
};
