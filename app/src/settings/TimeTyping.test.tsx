// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, beforeEach, expect, it } from "vitest";
import { act, cleanup, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { timeTyping } from "../typingTimes";
import { diagnosticsGroup } from "./diagnostics";
import { OnItsPage } from "./settingsStory.testkit";

/**
 * **Settings › You › Diagnostics' Time typing says what is so** (`typingTimes.ts`): closing the
 * main window hides it with its page still there, so the switch is still drawn when it is shown
 * again.
 */

beforeEach(() =>
  mockIPC((cmd) => (cmd === "detailed_remote_log" ? { until: null } : null), {
    shouldMockEvents: true,
  }),
);

afterEach(() => {
  timeTyping(false);
  cleanup();
  clearMocks();
});

it("reads off once the window was closed, with Settings still open in it", async () => {
  render(<OnItsPage group={diagnosticsGroup()} />);
  const time = await screen.findByRole("switch", { name: "Time typing" });
  await userEvent.click(time);
  await waitFor(() => expect(time).toBeChecked());

  await act(() => emit("typing-not-timed"));

  await waitFor(() => expect(time).not.toBeChecked());
});
