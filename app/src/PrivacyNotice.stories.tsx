// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The privacy notice over a page** (#10707), as Settings opens it: `PRIVACY.md`, a draft, read
 * offline. The question shows the same text in its own dialog (`WhatPurlisMaySend.stories.tsx`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, waitFor, within } from "storybook/test";
import { PrivacyNoticeDialog } from "./PrivacyNotice";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const meta = {
  component: PrivacyNoticeDialog,
  args: { onClose: fn() },
  parameters: { layout: "fullscreen", screenshot: "page" },
} satisfies Meta<typeof PrivacyNoticeDialog>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Read from its start**: Tab reaches the text, which the arrows then scroll, and Close after
 *  it; Esc closes it. */
export const Reading: Story = {
  play: async ({ args, userEvent }) => {
    const dialog = await within(document.body).findByRole("dialog", { name: "Privacy notice" });
    await within(dialog).findByText(/This is a draft/);
    await userEvent.tab();
    await untilFocused(
      () => within(dialog).getByRole("group", { name: "Privacy notice" }),
      "Tab reaches the text",
    );
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => within(dialog).getByRole("button", { name: "Close" }),
      "Tab reaches Close",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(args.onClose).toHaveBeenCalledOnce());
  },
};
