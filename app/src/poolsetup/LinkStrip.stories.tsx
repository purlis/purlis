// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Where a pool's link stands, under Pool setup's status bar** (#7865 part 1, the prototype's
 * bar C): a link that keeps failing and is tried again, one that is up, and one purlis stopped
 * trying, with the last link folded and the keyboard's way through it. The clock is pinned, so
 * the countdown says the same in every picture.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, within } from "storybook/test";
import { expectFocusInSight, pinnedNow } from "../stories.testkit";
import { LinkStrip } from "./LinkStrip";

const meta = {
  component: LinkStrip,
  args: {
    pool: "lab",
    standing: {
      state: "unreachable",
      cause: "unreachable",
      attempt: 4,
      next_try_in_ms: 8000,
      last_link: [
        { step: "link_check", outcome: "done", ms: 40 },
        { step: "link_dial", outcome: "refused", ms: 3 },
      ],
      rtt_ms: null,
      last_found: "no-answer",
    },
    onTryNow: fn(),
  },
  decorators: [
    pinnedNow("2026-11-29T12:00:00Z"),
    (Story) => (
      <div style={{ maxWidth: 720 }} className="pool-setup-page">
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof LinkStrip>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Unreachable: its try and the next, Try now, and the last link folded. Tab walks Try now, then
 *  Last link, which Enter opens. */
export const Retrying: Story = {
  play: async ({ canvasElement, args, userEvent }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("Try 4")).toBeVisible();
    await expect(canvas.getByText("Next try in 8 s")).toBeVisible();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Try now" })).toHaveFocus();
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onTryNow).toHaveBeenCalled();
    await userEvent.tab();
    const fold = canvas.getByRole("button", { name: "Last link" });
    await expect(fold).toHaveFocus();
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(canvas.getByText("Reaching lab: failed after 3 ms")).toBeVisible();
  },
};

/** Linked: its round trip and its last check, and no Try now. */
export const Linked: Story = {
  args: {
    standing: {
      state: "linked",
      cause: null,
      attempt: 0,
      next_try_in_ms: null,
      last_link: [
        { step: "link_check", outcome: "done", ms: 38 },
        { step: "link_handshake", outcome: "done", ms: 41 },
        { step: "link_dial", outcome: "done", ms: 182 },
      ],
      rtt_ms: 38,
      last_found: "passed",
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("Round trip 38 ms")).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Try now" })).toBeNull();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Last link" })).toHaveFocus();
  },
};

/** The machine turned the link away: purlis stopped trying, so no next try is counted. */
export const TurnedAway: Story = {
  args: {
    standing: {
      state: "refused",
      cause: "refused",
      attempt: 1,
      next_try_in_ms: null,
      last_link: [
        { step: "link_dial", outcome: "done", ms: 210 },
        { step: "link_handshake", outcome: "refused", ms: 12 },
      ],
      rtt_ms: null,
      last_found: "sign-in-refused",
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("Turned away")).toBeVisible();
    await expect(
      canvas.getByText("Last check: The machine didn't accept your sign-in"),
    ).toBeVisible();
    await expect(canvas.queryByText(/Next try/)).toBeNull();
  },
};
