// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **An update that left the project as it was** (qw348): the Notice says why, and its button is
 * Save where Save itself brings the incoming commits in, and Save, then update elsewhere (#10580).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import { UpdateLeftNotice } from "./SavingUpdate";
import { expectFocusInSight } from "./stories.testkit";

const meta = {
  component: UpdateLeftNotice,
  args: {
    left: {
      outcome: "left",
      reason: "unsaved",
      said: "Not updated: the incoming commits change notes/plan.md, which has changes here that are not saved. Nothing was changed.",
      files: ["notes/plan.md"],
      whole: true,
      lines: [],
    },
    busy: false,
    canSave: true,
    bringsIn: true,
    onUpdate: fn(),
    onSave: fn(),
    onSaveThenUpdate: fn(),
    onTerminal: fn(),
    onDismiss: fn(),
  },
} satisfies Meta<typeof UpdateLeftNotice>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Save brings the incoming commits in: it is the one button, reached and pressed by keyboard. */
export const SaveBringsThemIn: Story = {
  play: async ({ canvasElement, args }) => {
    await userEvent.tab();
    await expect(within(canvasElement).getByRole("button", { name: "Save" })).toHaveFocus();
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onSave).toHaveBeenCalledOnce();
  },
};

/** Save stops at a commit or a request, so the update follows it. */
export const SaveThenUpdate: Story = {
  args: { bringsIn: false },
  play: async ({ canvasElement, args }) => {
    await userEvent.tab();
    await expect(
      within(canvasElement).getByRole("button", { name: "Save, then update" }),
    ).toHaveFocus();
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onSaveThenUpdate).toHaveBeenCalledOnce();
  },
};
