// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { act, cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { countInterrupts } from "./interruptBudget";
import { UNANSWERED } from "./reportAnswers";
import { REPORT_SAMPLES, standIn, standing, USAGE_SAMPLE, type Core } from "./usageData.testkit";
import { AskWhatPurlisMaySend } from "./WhatPurlisMaySend";

/**
 * **Someone new answers Usage data beside the two choices about reports** (#10707): one dialog,
 * three choices, nothing chosen for the person. The core is stood in at its command boundary,
 * under a test recipient. A build with none asks about reports alone, as it did before.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

const TITLE = "Choose what purlis may send";
const TODAYS = "Help fix purlis";
const dialog = () => screen.findByRole("dialog", { name: TITLE });
const save = () => screen.getByRole("button", { name: "Save" });
const choose = (stream: string, answer: string) =>
  userEvent.click(
    within(screen.getByRole("radiogroup", { name: stream })).getByRole("radio", { name: answer }),
  );

/** A launch over what `held` keeps, once both answers have been read and drawn. */
async function launch(held: Partial<Core> = {}): Promise<Core> {
  cleanup();
  const core = standIn(held);
  render(<AskWhatPurlisMaySend />);
  await act(async () => {
    await new Promise((settle) => setTimeout(settle, 0));
  });
  return core;
}

describe("the question with Usage data as a third choice", () => {
  it("asks all three with nothing chosen, in the ticket's words", async () => {
    await launch();
    const asked = await dialog();

    for (const stream of ["Crash reports", "Agent drafts", "Usage data"]) {
      const group = within(asked).getByRole("radiogroup", { name: stream });
      for (const radio of within(group).getAllByRole("radio")) expect(radio).not.toBeChecked();
    }
    const usage = within(asked).getByRole("radiogroup", { name: "Usage data" });
    expect(
      within(usage)
        .getAllByRole("radio")
        .map((one) => one.closest("label")?.textContent),
    ).toEqual(["Send", "Don't send"]);
    expect(usage).toHaveAccessibleDescription(
      "At most once a day, purlis sends which main features you used and roughly how often, where you got stuck in setup or on its screens, and your purlis and OS versions. It goes to PostHog in the EU, for EasyDMARC, Inc., under a random ID for this device.",
    );
    expect(screen.queryByText(/\banonymous/i)).not.toBeInTheDocument();
  });

  it("holds Save until all three are answered, and Return answers none", async () => {
    const core = await launch();
    await dialog();

    await choose("Crash reports", "Send");
    await choose("Agent drafts", "Allow");
    expect(save()).toHaveAttribute("aria-disabled", "true");
    await choose("Usage data", "Send");
    expect(save()).not.toHaveAttribute("aria-disabled");
    await userEvent.keyboard("{Enter}");
    expect(core.answers).toEqual([]);
    expect(core.reports).toEqual(UNANSWERED);
  });

  for (const yes of [true, false])
    it(`keeps ${yes ? "a yes" : "a no"} to Usage data apart from the answers about reports`, async () => {
      const core = await launch();
      await dialog();

      await choose("Crash reports", yes ? "Don't send" : "Send");
      await choose("Agent drafts", "Don't allow");
      await choose("Usage data", yes ? "Send" : "Don't send");
      await userEvent.click(save());

      await waitFor(() => expect(core.answers).toEqual([yes]));
      expect(core.reports).toEqual({
        ...UNANSWERED,
        crash_reports: !yes,
        agent_drafts: false,
        asked: true,
      });
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

      await launch(core);
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });

  for (const how of ["Not now", "Esc"])
    it(`means no on ${how}, whatever was chosen, and is not asked again`, async () => {
      const core = await launch();
      const asked = await dialog();
      await choose("Usage data", "Send");

      if (how === "Esc") await userEvent.keyboard("{Escape}");
      else await userEvent.click(within(asked).getByRole("button", { name: "Not now" }));

      await waitFor(() => expect(core.answers).toEqual([false]));
      expect(core.reports).toEqual({ ...UNANSWERED, asked: true });
      await launch(core);
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });

  it("shows the exact sample bytes in the same dialog, and Back keeps what was chosen", async () => {
    const core = await launch();
    await dialog();
    await choose("Usage data", "Send");

    await userEvent.click(screen.getByRole("button", { name: "See exactly what's sent…" }));

    const reading = await screen.findByRole("dialog", { name: "What purlis sends" });
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    for (const bytes of [USAGE_SAMPLE, REPORT_SAMPLES.crash, REPORT_SAMPLES.draft])
      await waitFor(() =>
        expect(
          within(reading).getAllByText((_, node) => node?.textContent === bytes, {
            selector: "code",
          }),
        ).toHaveLength(1),
      );
    expect(within(reading).getByText(/sees your IP address/)).toBeInTheDocument();

    // Esc goes back, and answers nothing.
    await userEvent.keyboard("{Escape}");
    await dialog();
    expect(core.answers).toEqual([]);
    expect(
      within(screen.getByRole("radiogroup", { name: "Usage data" })).getByRole("radio", {
        name: "Send",
      }),
    ).toBeChecked();
    expect(screen.getByRole("button", { name: "See exactly what's sent…" })).toHaveFocus();
  });

  it("opens the privacy notice in the same dialog, and goes back to the button that did", async () => {
    await launch();
    await dialog();

    await userEvent.click(screen.getByRole("button", { name: "Read the privacy notice…" }));

    const reading = await screen.findByRole("dialog", { name: "Privacy notice" });
    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(within(reading).getByText(/This is a draft/)).toBeInTheDocument();
    await userEvent.click(within(reading).getByRole("button", { name: "Back to your choices" }));
    await dialog();
    expect(screen.getByRole("button", { name: "Read the privacy notice…" })).toHaveFocus();
  });
});

it("goes once another window was answered, so Esc here never undoes that yes", async () => {
  const core = await launch();
  await dialog();
  core.usage = standing("yes");

  fireEvent.focus(window);

  await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  expect(core.answers).toEqual([]);
  expect(core.reports).toEqual(UNANSWERED);
});

it("goes back once while Esc is held, and answers nothing", async () => {
  const core = await launch();
  await dialog();
  await userEvent.click(screen.getByRole("button", { name: "Read the privacy notice…" }));
  await screen.findByRole("dialog", { name: "Privacy notice" });

  await userEvent.keyboard("{Escape}");
  const back = await dialog();
  fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape", repeat: true });

  expect(back).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("dialog", { name: TITLE })).toBeInTheDocument());
  expect(core.answers).toEqual([]);
  expect(core.reports.asked).toBe(false);
});

it("shows Usage data's sample where the report samples cannot be made, and says why", async () => {
  await launch({ noReportSamples: "the version could not be read" });
  await dialog();

  await userEvent.click(screen.getByRole("button", { name: "See exactly what's sent…" }));

  await screen.findByText("The report samples could not be made: the version could not be read");
  expect(screen.getByText(USAGE_SAMPLE)).toBeInTheDocument();
});

describe("the question about reports as it is today", () => {
  for (const [why, usage] of [
    ["in a build with no recipient", standing("no_recipient")],
    ["while DO_NOT_TRACK is set", standing("not_answered", true)],
    ["once Usage data is answered", standing("said_no")],
  ] as const)
    it(`is asked ${why}, and answers nothing about Usage data`, async () => {
      const core = await launch({ usage });

      const asked = await screen.findByRole("dialog", { name: TODAYS });
      expect(within(asked).getAllByRole("radiogroup")).toHaveLength(2);
      expect(within(asked).queryByText(/usage data/i)).not.toBeInTheDocument();
      expect(within(asked).queryByRole("button", { name: /Privacy/ })).not.toBeInTheDocument();
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(core.reports.asked).toBe(true));
      expect(core.answers).toEqual([]);
    });
});

it("costs a new person the one prompt it did before Usage data was asked about", async () => {
  for (const [usage, title] of [
    [standing("no_recipient"), TODAYS],
    [standing("not_answered"), TITLE],
  ] as const) {
    cleanup();
    const counted = countInterrupts();
    const core = await launch({ usage });
    await screen.findByRole("dialog", { name: title });
    await userEvent.click(screen.getByRole("button", { name: "Not now" }));
    await waitFor(() => expect(core.reports.asked).toBe(true));
    expect(counted.asked()).toEqual([title]);
    counted.stop();
  }
});

it("asks nobody who has answered about reports: the Notice is theirs", async () => {
  await launch({ reports: { ...UNANSWERED, asked: true } });
  expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
});
