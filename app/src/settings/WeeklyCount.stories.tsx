// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **You › Usage data › Weekly count** (#10709): its row alone, over a stood-in core
 * (`usageData.testkit.ts`). The page it is on has stories of its own (`UsageData.stories.tsx`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor } from "storybook/test";
import { clearMocks } from "@tauri-apps/api/mocks";
import { expectFocusInSight, tabInto } from "../stories.testkit";
import { standIn, type Core } from "../usageData.testkit";
import { LiveRow } from "./SettingsTab";
import { weeklyCount } from "./weeklyCount";

let core: Core;

const meta = {
  component: LiveRow,
  args: { setting: weeklyCount },
  // What this machine holds: a story's `parameters.core`, the count on by default.
  beforeEach: ({ parameters }) => {
    core = standIn(parameters.core as Partial<Core> | undefined);
    return () => clearMocks();
  },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 720 }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof LiveRow>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Turned off**: Tab reaches the switch, on until then, and Space turns it off. */
export const TurnedOff: Story = {
  play: async ({ canvas, userEvent }) => {
    const control = await canvas.findByRole("switch", { name: "Weekly count" });
    await waitFor(() => expect(control).toBeEnabled());
    await expect(control).toBeChecked();
    await tabInto(() => control);
    expectFocusInSight();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(core.weekly.on).toBe(false));
    await expect(control).not.toBeChecked();
  },
};

/** **`DO_NOT_TRACK` over the switch**: said on the page, and the switch can still be turned off. */
export const HeldByDoNotTrack: Story = {
  parameters: { core: { weekly: { on: true, do_not_track: true } } },
  play: async ({ canvas, userEvent }) => {
    await expect(await canvas.findByText("The weekly count is off")).toBeVisible();
    const control = canvas.getByRole("switch", { name: "Weekly count" });
    await tabInto(() => control);
    expectFocusInSight();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(core.weekly.on).toBe(false));
    await expect(canvas.getByText("The weekly count is off")).toBeVisible();
  },
};
