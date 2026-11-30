// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The pending family** (R-448): what purlis is still reading, as the Changes view says it (its
 * words coloured by where it stands) and as the Explorer says it (in the secondary role). Nothing
 * in it takes the keyboard. Each held to axe and compared with its baseline
 * (`docs/component-stories.md`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect } from "storybook/test";
import { Pending } from "./Pending";

const meta = {
  component: Pending,
  args: { children: "Reading the project…" },
} satisfies Meta<typeof Pending>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Its words and its mark, and no Tab stop: Tab passes it by. */
const saysItAndTakesNoKeyboard: Story["play"] = async ({ canvas, args, userEvent }) => {
  await expect(canvas.getByText(String(args.children))).toBeVisible();
  await userEvent.tab();
  await expect(document.activeElement).toBe(document.body);
};

/** As the Changes view says it: its words take the colour of where it stands. */
export const InTheChangesView: Story = { play: saysItAndTakesNoKeyboard };

/** As the Explorer says it: its words in the secondary role. */
export const InTheExplorer: Story = {
  args: { secondary: true, children: "Finding files…" },
  play: saysItAndTakesNoKeyboard,
};
