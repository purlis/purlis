// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What someone new is asked** (#10707, spec #10702, the prototype's variant A): Usage data
 * beside the two choices about reports, nothing chosen, with a sample's bytes and the privacy
 * notice read in the same dialog. Drawn, held to axe, walked by the keyboard and pictured in
 * every pictured theme cell (`docs/component-stories.md`). The core is stood in at its command
 * boundary under a test recipient, since no build has a real one.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import { clearMocks } from "@tauri-apps/api/mocks";
import { UNANSWERED } from "./reportAnswers";
import { expectFocusInSight, untilFocused } from "./stories.testkit";
import { standIn, standing, type Core } from "./usageData.testkit";
import { AskWhatPurlisMaySend } from "./WhatPurlisMaySend";

let core: Core;

const meta = {
  component: AskWhatPurlisMaySend,
  parameters: { layout: "fullscreen", screenshot: "page" },
  beforeEach: ({ parameters }) => {
    core = standIn(parameters.held as Partial<Core> | undefined);
    return () => clearMocks();
  },
} satisfies Meta<typeof AskWhatPurlisMaySend>;

export default meta;
type Story = StoryObj<typeof meta>;

const dialog = (name: string) => within(document.body).findByRole("dialog", { name });
const asked = () => dialog("Choose what purlis may send");
const choice = (inside: HTMLElement, stream: string, answer: string) =>
  within(within(inside).getByRole("radiogroup", { name: stream })).getByRole("radio", {
    name: answer,
  });

/** **Unanswered**: nothing chosen, Save held. Tab walks the three choices to the two ways to
 *  read more, and picks none on the way. */
export const Unanswered: Story = {
  play: async ({ userEvent }) => {
    const question = await asked();
    for (const radio of within(question).getAllByRole("radio"))
      await expect(radio).not.toBeChecked();
    await expect(within(question).getByRole("button", { name: "Save" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    for (const [stream, first] of [
      ["Crash reports", "Send"],
      ["Agent drafts", "Allow"],
      ["Usage data", "Send"],
    ]) {
      await userEvent.tab();
      await untilFocused(() => choice(question, stream, first), `Tab reaches ${stream}`);
      expectFocusInSight();
    }
    for (const name of ["See exactly what's sent…", "Read the privacy notice…"]) {
      await userEvent.tab();
      await untilFocused(
        () => within(question).getByRole("button", { name }),
        `Tab goes on to ${name}`,
      );
      expectFocusInSight();
    }
    for (const radio of within(question).getAllByRole("radio"))
      await expect(radio).not.toBeChecked();
    await expect(core.answers).toEqual([]);
  },
};

/** **All answered**: Save is on. It is pictured before it is pressed, in the story after. */
export const AllAnswered: Story = {
  play: async ({ userEvent }) => {
    const question = await asked();
    await userEvent.click(choice(question, "Crash reports", "Send"));
    await userEvent.click(choice(question, "Agent drafts", "Don't allow"));
    await userEvent.click(choice(question, "Usage data", "Don't send"));
    const save = within(question).getByRole("button", { name: "Save" });
    await expect(save).not.toHaveAttribute("aria-disabled");
    save.focus();
    await untilFocused(() => save, "Save takes the keyboard");
    expectFocusInSight();
  },
};

/** **Saved from the keyboard**: each answer is kept as its own. Nothing is left to picture. */
export const Saved: Story = {
  parameters: { screenshot: false },
  play: async ({ userEvent }) => {
    const question = await asked();
    await userEvent.click(choice(question, "Crash reports", "Don't send"));
    await userEvent.click(choice(question, "Agent drafts", "Don't allow"));
    await userEvent.click(choice(question, "Usage data", "Send"));
    within(question).getByRole("button", { name: "Save" }).focus();
    await userEvent.keyboard(" ");
    await waitFor(() => expect(core.answers).toEqual([true]));
    await expect(core.reports).toEqual({
      ...UNANSWERED,
      crash_reports: false,
      agent_drafts: false,
      asked: true,
    });
    await waitFor(() => expect(within(document.body).queryByRole("dialog")).toBeNull());
  },
};

/** **Not now, by Esc**: a no to Usage data, neither kind of report answered, not asked again. */
export const NotNowByEsc: Story = {
  parameters: { screenshot: false },
  play: async ({ userEvent }) => {
    await asked();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(core.answers).toEqual([false]));
    await expect(core.reports).toEqual({ ...UNANSWERED, asked: true });
    await waitFor(() => expect(within(document.body).queryByRole("dialog")).toBeNull());
  },
};

/** **What is sent**: the samples' bytes in the choices' place, in the same dialog. */
export const WhatIsSent: Story = {
  play: async ({ userEvent }) => {
    const question = await asked();
    within(question).getByRole("button", { name: "See exactly what's sent…" }).focus();
    await userEvent.keyboard("{Enter}");
    const reading = await dialog("What purlis sends");
    await within(reading).findByText(/first_chat_answered/);
    await within(reading).findByText(/"written_by":"agent"/);
    await expect(within(document.body).getAllByRole("dialog")).toHaveLength(1);
    await untilFocused(
      () => within(reading).getByRole("group", { name: "The text of What purlis sends" }),
      "what is read takes the keyboard",
    );
  },
};

/** **No report samples**: Usage data's is still shown, with why the others are not. */
export const ReportSamplesNotMade: Story = {
  parameters: { held: { noReportSamples: "the version could not be read" } },
  play: async ({ userEvent }) => {
    const question = await asked();
    await userEvent.click(
      within(question).getByRole("button", { name: "See exactly what's sent…" }),
    );
    const reading = await dialog("What purlis sends");
    await within(reading).findByText(/The report samples could not be made/);
    await within(reading).findByText(/first_chat_answered/);
    await untilFocused(
      () => within(reading).getByRole("group", { name: "The text of What purlis sends" }),
      "what is read takes the keyboard",
    );
  },
};

/** **The privacy notice**, a draft, read in the same dialog. */
export const ReadingThePrivacyNotice: Story = {
  play: async ({ userEvent }) => {
    const question = await asked();
    within(question).getByRole("button", { name: "Read the privacy notice…" }).focus();
    await userEvent.keyboard("{Enter}");
    const reading = await dialog("Privacy notice");
    await within(reading).findByText(/This is a draft/);
    await untilFocused(
      () => within(reading).getByRole("group", { name: "The text of Privacy notice" }),
      "what is read takes the keyboard",
    );
    await userEvent.tab();
    await untilFocused(
      () => within(reading).getByRole("button", { name: "Back to your choices" }),
      "Tab reaches the way back",
    );
    expectFocusInSight();
    await userEvent.tab({ shift: true });
    await untilFocused(
      () => within(reading).getByRole("group", { name: "Privacy notice" }),
      "Shift and Tab go back to the text, which the dialog's body scrolls",
    );
    expectFocusInSight();
  },
};

/** **Back from it by Esc**: the choices are as they were, and the button that opened it has the
 *  keyboard. */
export const BackFromReading: Story = {
  parameters: { screenshot: false },
  play: async ({ userEvent }) => {
    const question = await asked();
    await userEvent.click(choice(question, "Usage data", "Send"));
    within(question).getByRole("button", { name: "Read the privacy notice…" }).focus();
    await userEvent.keyboard("{Enter}");
    await dialog("Privacy notice");
    await userEvent.keyboard("{Escape}");
    const back = await asked();
    await untilFocused(
      () => within(back).getByRole("button", { name: "Read the privacy notice…" }),
      "the button that opened it takes the keyboard back",
    );
    expectFocusInSight();
    await expect(choice(back, "Usage data", "Send")).toBeChecked();
    await expect(core.answers).toEqual([]);
  },
};

/** **A build with no recipient**, as every build is today: the question about reports alone,
 *  which `ReportConsent.stories.tsx` pictures. */
export const NoRecipient: Story = {
  parameters: { held: { usage: standing("no_recipient") }, screenshot: false },
  play: async ({ userEvent }) => {
    const question = await dialog("Help fix purlis");
    await expect(within(question).getAllByRole("radiogroup")).toHaveLength(2);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(core.reports.asked).toBe(true));
    await expect(core.answers).toEqual([]);
  },
};
