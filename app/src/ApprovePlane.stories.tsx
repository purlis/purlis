// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The approval question pressed too soon** (#11035): its yes does nothing until the question has
 * stood, and the line beside the answers says so, whole, in room held from the start. At the
 * window's text, and at twice it in a narrow window, where the line stands over the answers.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, within } from "storybook/test";
import { ApprovePlane } from "./ApprovePlane";
import { atTwiceTheText, expectFocusInSight, inAWindow, untilFocused } from "./stories.testkit";

const meta = {
  component: ApprovePlane,
  args: {
    ask: {
      path: "/work/alpha",
      contributes: {
        plugins: [["review-kit", "from the marketplace purlis-tools"]],
        env: [],
        starts: [],
        profiles: [],
        grants: [["steward", "Bash(git status), Read"]],
        fonts: [],
      },
      changes: ["it now enables the plugin review-kit"],
      first: false,
    },
    onApprove: fn(),
    onCancel: fn(),
  },
  parameters: { screenshot: "page" },
} satisfies Meta<typeof ApprovePlane>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Where the dialog and its answers stand, to the pixel. */
const places = (dialog: HTMLElement) =>
  [dialog, ...within(dialog).getAllByRole("button")].map((one) => {
    const { left, top, width, height } = one.getBoundingClientRect();
    return [left, top, width, height].map(Math.round);
  });

/** Presses the yes from the keyboard as soon as it can: it says why nothing was done, all of it in
 *  sight, and nothing in the dialog has moved. */
const pressedTooSoon: Story["play"] = async ({ args, userEvent }) => {
  const dialog = await within(document.body).findByRole("dialog", {
    name: "This project has changed since you approved it",
  });
  const answer = (name: string) => within(dialog).getByRole("button", { name });
  await untilFocused(() => answer("Cancel"), "the question starts on Cancel");
  const before = places(dialog);
  await userEvent.tab();
  await untilFocused(() => answer("Open it anyway"), "Tab moves to the yes");
  await userEvent.keyboard("{Enter}");

  const said = within(dialog).getByText("Too soon. Read it, then press again.");
  await expect(within(dialog).getByRole("status")).toContainElement(said);
  await expect(args.onApprove).not.toHaveBeenCalled();
  await expect(places(dialog)).toEqual(before);
  // Whole: inside the room its footer gives it, and clear of the answers.
  const words = said.getBoundingClientRect();
  const room = said.closest('[data-part="summary"]')?.getBoundingClientRect();
  if (room === undefined) throw new Error("the line is not in the dialog's footer");
  await expect(words.right).toBeLessThanOrEqual(room.right + 0.5);
  await expect(words.bottom).toBeLessThanOrEqual(room.bottom + 0.5);
  await expect(words.bottom).toBeLessThanOrEqual(window.innerHeight);
  const cancel = answer("Cancel").getBoundingClientRect();
  await expect(words.right <= cancel.left || words.bottom <= cancel.top).toBe(true);
  expectFocusInSight();
};

export const PressedTooSoon: Story = { play: pressedTooSoon };

/** No picture: the window is resized for the play, which measures the line itself. What it lists
 *  scrolls here, and axe holds that the keyboard can scroll it. */
export const PressedTooSoonNarrowAtTwiceTheText: Story = {
  parameters: { screenshot: false },
  decorators: [atTwiceTheText],
  play: async (context) => {
    await inAWindow(520, 800);
    await pressedTooSoon(context);
  },
};
