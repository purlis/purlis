// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, expect, it } from "vitest";
import { act, cleanup, render, screen, within } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { standIn, standing } from "../usageData.testkit";
import { LiveRow, ShownWhile } from "./SettingsTab";
import { notYet, type LiveSetting } from "./groups";
import { reportsGroup } from "./reports";

/**
 * **The privacy notice from Settings** (#10707): offline, in a build that has somewhere to send
 * Usage data. A build with none shows Settings as it did.
 */

afterEach(() => {
  cleanup();
  clearMocks();
});

async function rows(usage: ReturnType<typeof standing>) {
  standIn({ usage });
  render(
    <>
      {reportsGroup().settings.map((one) => (
        <ShownWhile key={one.id} useShown={(one as LiveSetting).useShown}>
          <LiveRow setting={one as LiveSetting} />
        </ShownWhile>
      ))}
    </>,
  );
  await act(async () => {
    await new Promise((settled) => setTimeout(settled, 0));
  });
}

/** Whether the palette and the search list the row: they ask without drawing it. */
const listed = () =>
  reportsGroup().settings.some((one) => one.label === "Privacy notice" && !notYet(one));

it("opens the notice, whatever was answered", async () => {
  await rows(standing("said_no"));
  expect(listed()).toBe(true);

  await userEvent.click(screen.getByRole("button", { name: "Read the privacy notice…" }));

  const read = await screen.findByRole("dialog", { name: "Privacy notice" });
  expect(within(read).getByText(/This is a draft/)).toBeInTheDocument();
});

it("is not listed in a build with no recipient", async () => {
  await rows(standing("no_recipient"));
  expect(listed()).toBe(false);

  expect(screen.getByText("Sent from this machine")).toBeInTheDocument();
  expect(
    screen.queryByRole("button", { name: "Read the privacy notice…" }),
  ).not.toBeInTheDocument();
});
