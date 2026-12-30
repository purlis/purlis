// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useEffect } from "react";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import type { ReportConsent } from "./bindings";
import { aWindow } from "./projectSwitch.testkit";
import { forgetReportConsent, UNANSWERED } from "./reportAnswers";
import { showSettingsLink } from "./settings/show";
import { forgetInboxOpen, inboxOpenAtLaunch } from "./test-inbox";
import { standing } from "./usageData.testkit";
import { forgetUsageData } from "./usageDataAnswers";

/**
 * **A question about what purlis may send that cannot be drawn takes only itself** (#11035),
 * against the whole window, and its Close is no answer: the core is told nothing.
 */

const fault = vi.hoisted(() => ({ asking: true, closing: false }));
vi.mock("./UsageDataQuestion", async (original) => {
  const real = await original<typeof import("./UsageDataQuestion")>();
  /** What both questions are drawn with. */
  function AskingDialog(props: Parameters<typeof real.AskingDialog>[0]) {
    if (fault.asking) throw new Error("the question broke");
    useEffect(
      () => () => {
        if (fault.closing) throw new Error("the question broke as it closed");
      },
      [],
    );
    return <real.AskingDialog {...props} />;
  }
  return { ...real, AskingDialog };
});
vi.mock("./SessionPane", () => ({
  SessionPane: ({ session }: { session: number }) => <div data-testid="pane">chat {session}</div>,
}));

const forget = () => {
  forgetReportConsent();
  forgetUsageData();
};
beforeEach(() => {
  Object.assign(fault, { asking: true, closing: false });
  forget();
  inboxOpenAtLaunch();
  // React says each caught error on the console, by design.
  vi.spyOn(console, "error").mockImplementation(() => undefined);
});
afterEach(() => {
  cleanup();
  clearMocks();
  forget();
  forgetInboxOpen();
  vi.restoreAllMocks();
});

/** A window with one chat, over a core that keeps `reports` and has no answer about Usage data.
 *  The core says what it keeps only once the window is up, since a question hides what is under
 *  it from `aWindow`. `answers` is each command that keeps an answer it was sent. */
const launch = async (reports: ReportConsent) => {
  let say: (kept: ReportConsent) => void = () => undefined;
  const said = new Promise<ReportConsent>((settle) => (say = settle));
  const core = await aWindow(
    { projects: 1, chats: 1, workspaces: 1 },
    {
      report_consent: () => said,
      usage_data: () => standing("not_answered"),
      answer_usage_data: () => ({ ids: [], sent_list_left: null }),
    },
  );
  await act(async () => say(reports));
  const answers = () =>
    core.asked
      .map(({ cmd }) => cmd)
      .filter((cmd) => cmd === "answer_usage_data" || cmd === "keep_report_consent");
  return { core, answers };
};

const BROKE = { name: "This dialog hit an error" };
const close = async () => {
  const broke = await screen.findByRole("dialog", BROKE);
  await userEvent.click(within(broke).getByRole("button", { name: "Close" }));
};
const theRestIsThere = async () => {
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByTestId("pane")).toBeInTheDocument();
};

describe("the question someone new is asked", () => {
  it("leaves the window when it cannot be drawn, and Close answers nothing", async () => {
    const { answers } = await launch(UNANSWERED);
    await close();

    await theRestIsThere();
    expect(answers()).toEqual([]);
  }, 60_000);

  it("leaves the window, saying nothing, when it fails as it is answered", async () => {
    Object.assign(fault, { asking: false, closing: true });
    const { answers } = await launch(UNANSWERED);
    await userEvent.click(await screen.findByRole("button", { name: "Not now" }));

    await theRestIsThere();
    // Each once. Neither waits for the other, so which goes first says nothing.
    expect(answers().sort()).toEqual(["answer_usage_data", "keep_report_consent"]);
  }, 60_000);

  it("leaves the window when it fails as Settings takes its place", async () => {
    Object.assign(fault, { asking: false, closing: true });
    await launch(UNANSWERED);
    await screen.findByRole("button", { name: "Not now" });
    act(() => showSettingsLink({ group: "you.text" }));

    expect(await screen.findByRole("region", { name: "Settings" })).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
  }, 60_000);

  it("gives way to another question when it cannot be drawn, as it does whole", async () => {
    const { core, answers } = await launch(UNANSWERED);
    await screen.findByRole("dialog", BROKE);
    await core.say("quit-asked");

    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    // Under the other question it would be hidden from the keyboard, and still there.
    expect(screen.queryByRole("dialog", { ...BROKE, hidden: true })).toBeNull();
    expect(answers()).toEqual([]);
  }, 60_000);
});

describe("the question the Notice about Usage data opens", () => {
  it("leaves the window and the Notice, answers nothing on Close, and opens again", async () => {
    const { answers } = await launch({ ...UNANSWERED, asked: true });
    const choose = () => screen.findByRole("button", { name: "Choose…" });
    await userEvent.click(await choose());
    await close();

    await theRestIsThere();
    expect(answers()).toEqual([]);

    fault.asking = false;
    await userEvent.click(await choose());
    expect(
      await screen.findByRole("dialog", { name: "Choose whether purlis may send usage data" }),
    ).toBeInTheDocument();
    expect(answers()).toEqual([]);
  }, 60_000);

  it("leaves the window, saying nothing, when it fails as it is answered", async () => {
    Object.assign(fault, { asking: false, closing: true });
    const { answers } = await launch({ ...UNANSWERED, asked: true });
    await userEvent.click(await screen.findByRole("button", { name: "Choose…" }));
    await userEvent.click(await screen.findByRole("button", { name: "Not now" }));

    await theRestIsThere();
    expect(answers()).toEqual(["answer_usage_data"]);
  }, 60_000);
});
