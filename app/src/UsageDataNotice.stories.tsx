// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The Notice about Usage data** (#10707, spec #10702, the prototype's variant B), for someone
 * who already answered about reports: Choose… opens the same row someone new is asked with, and
 * Dismiss means no. It stands again when what a yes was to has changed, and where an answer could
 * not be kept. The core is stood in at its command boundary under a test recipient.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import { clearMocks } from "@tauri-apps/api/mocks";
import { UNANSWERED } from "./reportAnswers";
import { expectFocusInSight, untilFocused } from "./stories.testkit";
import { standIn, standing, type Core } from "./usageData.testkit";
import { UsageDataNotice } from "./UsageDataNotice";

let core: Core;

const meta = {
  component: UsageDataNotice,
  parameters: { screenshot: "page" },
  beforeEach: ({ parameters }) => {
    core = standIn({
      reports: { ...UNANSWERED, crash_reports: true, agent_drafts: true, asked: true },
      ...(parameters.held as Partial<Core> | undefined),
    });
    return () => clearMocks();
  },
} satisfies Meta<typeof UsageDataNotice>;

export default meta;
type Story = StoryObj<typeof meta>;

const NAME = "Choose whether purlis may send usage data";
const notice = (inside: HTMLElement) => within(inside).findByRole("status", { name: NAME });
const gone = (inside: HTMLElement) =>
  waitFor(() => expect(within(inside).queryByRole("status", { name: NAME })).toBeNull());

/** **Asked once**: Tab reaches Choose…, then Dismiss. */
export const Asked: Story = {
  play: async ({ canvasElement, userEvent }) => {
    await expect(await notice(canvasElement)).toHaveTextContent("Nothing is sent now");
    for (const name of ["Choose…", "Dismiss"]) {
      await userEvent.tab();
      await untilFocused(
        () => within(canvasElement).getByRole("button", { name }),
        `Tab reaches ${name}`,
      );
      expectFocusInSight();
    }
  },
};

/** **Dismissed**: a no, for good. Nothing is left to picture. */
export const Dismissed: Story = {
  parameters: { screenshot: false },
  play: async ({ canvasElement, userEvent }) => {
    await notice(canvasElement);
    within(canvasElement).getByRole("button", { name: "Dismiss" }).focus();
    await userEvent.keyboard("{Enter}");
    await gone(canvasElement);
    await waitFor(() => expect(core.answers).toEqual([false]));
  },
};

/** **Choosing**: the one row, nothing chosen, Save held. */
export const Choosing: Story = {
  play: async ({ canvasElement, userEvent }) => {
    await notice(canvasElement);
    within(canvasElement).getByRole("button", { name: "Choose…" }).focus();
    await userEvent.keyboard("{Enter}");
    const asked = await within(document.body).findByRole("dialog", { name: NAME });
    for (const radio of within(asked).getAllByRole("radio")) await expect(radio).not.toBeChecked();
    await userEvent.tab();
    await untilFocused(
      () => within(asked).getByRole("radio", { name: "Send" }),
      "Tab reaches the choice",
    );
    expectFocusInSight();
  },
};

/** **What is sent**: Usage data's sample alone, in the choice's place. */
export const WhatIsSent: Story = {
  play: async ({ canvasElement, userEvent }) => {
    await notice(canvasElement);
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Choose…" }));
    const asked = await within(document.body).findByRole("dialog", { name: NAME });
    within(asked).getByRole("button", { name: "See exactly what's sent…" }).focus();
    await userEvent.keyboard("{Enter}");
    await untilFocused(
      () => within(document.body).getByRole("group", { name: "The text of What usage data sends" }),
      "what is read takes the keyboard",
    );
  },
};

/** **Not now, by Esc**: a no, and the Notice goes with the dialog. */
export const NotNowByEsc: Story = {
  parameters: { screenshot: false },
  play: async ({ canvasElement, userEvent }) => {
    await notice(canvasElement);
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Choose…" }));
    await within(document.body).findByRole("dialog", { name: NAME });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(core.answers).toEqual([false]));
    await waitFor(() => expect(within(document.body).queryByRole("dialog")).toBeNull());
    await gone(canvasElement);
  },
};

/** **Sending, from the keyboard**: the yes is kept and the Notice goes. */
export const Sending: Story = {
  parameters: { screenshot: false },
  play: async ({ canvasElement, userEvent }) => {
    await notice(canvasElement);
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Choose…" }));
    const asked = await within(document.body).findByRole("dialog", { name: NAME });
    await userEvent.click(within(asked).getByRole("radio", { name: "Send" }));
    within(asked).getByRole("button", { name: "Save" }).focus();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(core.answers).toEqual([true]));
    await gone(canvasElement);
  },
};

/** **Asked again**: the yes was to another company, recipient or notice. */
export const AskedAgain: Story = {
  parameters: { held: { usage: standing("other_terms") } },
  play: async ({ canvasElement }) => {
    await expect(await notice(canvasElement)).toHaveTextContent("has changed since you said yes");
  },
};

/** **A no after an earlier yes**: what was sent can still be deleted, and it says where. */
export const OffAfterAYes: Story = {
  parameters: { held: { usage: standing("other_terms") } },
  play: async ({ canvasElement, userEvent }) => {
    await notice(canvasElement);
    within(canvasElement).getByRole("button", { name: "Dismiss" }).focus();
    await userEvent.keyboard("{Enter}");
    const off = await within(canvasElement).findByRole("status", { name: "Usage data is off" });
    await expect(off).toHaveTextContent("Settings › You › Usage data");
    await userEvent.tab();
    await untilFocused(
      () => within(off).getByRole("button", { name: "Dismiss" }),
      "Tab reaches Dismiss",
    );
    expectFocusInSight();
  },
};

/** **Off, and the list of what was sent is still here**: it says where, for the person to delete. */
export const SentListLeft: Story = {
  parameters: {
    held: {
      usage: standing("other_terms"),
      sentListLeft:
        "purlis could not delete the list of what this machine sent: it is locked. Delete /config/purlis/usage-data/sent.jsonl yourself.",
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    await notice(canvasElement);
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Dismiss" }));
    const off = await within(canvasElement).findByRole("status", { name: "Usage data is off" });
    await expect(off).toHaveTextContent("sent.jsonl yourself");
  },
};

/** **Not kept**: it stands again, with why. */
export const NotKept: Story = {
  parameters: {
    held: { fails: "purlis could not keep your answer about Usage data: the disk is full" },
  },
  play: async ({ canvasElement, userEvent }) => {
    await notice(canvasElement);
    await userEvent.click(within(canvasElement).getByRole("button", { name: "Dismiss" }));
    await waitFor(async () =>
      expect(await notice(canvasElement)).toHaveTextContent("the disk is full"),
    );
  },
};
