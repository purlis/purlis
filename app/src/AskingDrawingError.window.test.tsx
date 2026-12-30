// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act, cleanup, screen, waitFor, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import type { ReportConsent } from "./bindings";
import { aWindow } from "./projectSwitch.testkit";
import { forgetReportConsent, UNANSWERED } from "./reportAnswers";
import { forgetInboxOpen, inboxOpenAtLaunch } from "./test-inbox";
import { standing } from "./usageData.testkit";
import { forgetUsageData } from "./usageDataAnswers";

/**
 * **A question about what purlis may send that cannot be drawn takes only itself** (#11035),
 * against the whole window, and its Close is no answer: the core is told nothing.
 */

const fault = vi.hoisted(() => ({ asking: true }));
vi.mock("./UsageDataQuestion", async (original) => {
  const real = await original<typeof import("./UsageDataQuestion")>();
  /** What both questions are drawn with. */
  function AskingDialog(props: Parameters<typeof real.AskingDialog>[0]) {
    if (fault.asking) throw new Error("the question broke");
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
  fault.asking = true;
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
 *  it from `aWindow`. Answers which commands that keep an answer it was sent. */
const launch = async (reports: ReportConsent) => {
  let say: (kept: ReportConsent) => void = () => undefined;
  const said = new Promise<ReportConsent>((settle) => (say = settle));
  const { asked } = await aWindow(
    { projects: 1, chats: 1, workspaces: 1 },
    { report_consent: () => said, usage_data: () => standing("not_answered") },
  );
  await act(async () => say(reports));
  return () =>
    asked
      .map(({ cmd }) => cmd)
      .filter((cmd) => cmd === "answer_usage_data" || cmd === "keep_report_consent");
};

const close = async () => {
  const broke = await screen.findByRole("dialog", { name: "This dialog hit an error" });
  await userEvent.click(within(broke).getByRole("button", { name: "Close" }));
};
const theRestIsThere = async () => {
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(screen.getByTestId("pane")).toBeInTheDocument();
};

describe("the question someone new is asked", () => {
  it("leaves the window when it cannot be drawn, and Close answers nothing", async () => {
    const answers = await launch(UNANSWERED);
    await close();

    await theRestIsThere();
    expect(answers()).toEqual([]);
  }, 60_000);
});

describe("the question the Notice about Usage data opens", () => {
  it("leaves the window and the Notice, answers nothing on Close, and opens again", async () => {
    const answers = await launch({ ...UNANSWERED, asked: true });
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
});
