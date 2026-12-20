// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Settings, covering the window** (#10011, spec #9987): the region the window draws over
 * everything but the title bar and the project rail, with its heading and Done, here with no
 * project open: the same Settings, at You, with Project and Workspace offered out of reach and
 * saying why (story 79). Drawn, held to axe, walked by the keyboard and pictured in every
 * pictured theme cell (`docs/component-stories.md`).
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { expectFocusInSight, pictureNow, untilFocused } from "../stories.testkit";
import { SettingsCover } from "./Cover";
import type { Level } from "./groups";
import { forgetGroups } from "./links";
import { NO_PROJECT } from "./SettingsTab";

/** Settings with no project open, whose level switcher changes its level as the window's does. */
function NoProject({ onDone }: { onDone: () => void }) {
  const [level, setLevel] = useState<Level>("you");
  return (
    <div style={{ blockSize: 680, inlineSize: 1040, display: "flex" }}>
      <SettingsCover level={level} onLevelChange={setLevel} onDone={onDone} />
    </div>
  );
}

const meta = {
  component: NoProject,
  args: { onDone: fn() },
  beforeEach: () => {
    forgetGroups();
    mockIPC(() => null);
    return () => clearMocks();
  },
} satisfies Meta<typeof NoProject>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **With no project open**: You is the level, Project and Workspace are drawn out of reach with
 * the reason under them, and the keyboard goes from the level to Done, which leaves.
 */
export const WithNoProjectOpen: Story = {
  play: async ({ canvasElement, args }) => {
    const canvas = within(canvasElement);
    const region = await canvas.findByRole("region", { name: "Settings" });
    const levels = within(region).getByRole("radiogroup", { name: "Level" });
    await waitFor(() => expect(within(levels).getByRole("radio", { name: "You" })).toBeChecked());
    await expect(within(levels).getByRole("radio", { name: "Project" })).toBeDisabled();
    await expect(within(levels).getByRole("radio", { name: "Workspace" })).toBeDisabled();
    await expect(
      within(levels).getByRole("radio", { name: "Project" }),
    ).toHaveAccessibleDescription(NO_PROJECT);

    const done = within(region).getByRole("button", { name: "Done" });
    done.focus();
    await untilFocused(() => done, "on Done");
    expectFocusInSight();
    await pictureNow();

    await userEvent.keyboard("{Enter}");
    await expect(args.onDone).toHaveBeenCalledTimes(1);
  },
};
