// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

import { afterEach, describe, expect, it } from "vitest";
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { userEvent } from "@testing-library/user-event";
import { clearMocks } from "@tauri-apps/api/mocks";
import { LiveRow } from "./SettingsTab";
import type { LiveSetting } from "./groups";
import { usageDataGroup } from "./usageData";
import { standIn, standing, type Core } from "../usageData.testkit";

/**
 * **You › Usage data › Weekly count** (#10709): the switch for the updater's weekly count, beside
 * the answer about usage data and apart from it.
 */
afterEach(() => {
  cleanup();
  clearMocks();
});

function open(core: Partial<Core> = {}): Core {
  const stood = standIn(core);
  render(
    usageDataGroup().settings.map((one) => <LiveRow key={one.id} setting={one as LiveSetting} />),
  );
  return stood;
}

const theSwitch = () => screen.getByRole("switch", { name: "Weekly count" });
const ready = () => waitFor(() => expect(theSwitch()).toBeEnabled());
const STOPPED = "The weekly count is off";

describe("the weekly count in Settings", () => {
  it("is on for someone who changed nothing, and says that updates do not need it", async () => {
    open();
    await ready();
    expect(theSwitch()).toBeChecked();
    expect(theSwitch()).toHaveAccessibleDescription(/Off, updates still arrive\./);
    expect(screen.queryByText(STOPPED)).not.toBeInTheDocument();
  });

  it("turns off at one press, and on again", async () => {
    const core = open();
    await ready();

    await userEvent.click(theSwitch());

    await waitFor(() => expect(core.weekly.on).toBe(false));
    expect(theSwitch()).not.toBeChecked();

    await userEvent.click(theSwitch());

    await waitFor(() => expect(core.weekly.on).toBe(true));
    expect(theSwitch()).toBeChecked();
  });

  it("keeps the last of two quick presses", async () => {
    const core = open();
    await ready();
    fireEvent.click(theSwitch());
    fireEvent.click(theSwitch());
    await waitFor(() => expect(theSwitch()).toBeChecked());
    expect(core.weekly.on).toBe(true);
  });

  it("leaves the answer about usage data as it is, and is left by it", async () => {
    const core = open({ usage: standing("not_answered") });
    await ready();
    await userEvent.click(theSwitch());
    await waitFor(() => expect(core.weekly.on).toBe(false));
    expect(core.answers).toEqual([]);
    expect(screen.getByRole("radio", { name: "Send" })).not.toBeChecked();

    await userEvent.click(screen.getByRole("radio", { name: "Send" }));

    await waitFor(() => expect(core.answers).toEqual([true]));
    expect(core.weekly.on).toBe(false);
    expect(theSwitch()).not.toBeChecked();
  });

  for (const on of [true, false])
    it(`says that DO_NOT_TRACK stops it while the switch is ${on ? "on" : "off"}`, async () => {
      const core = open({ weekly: { on, do_not_track: true } });
      expect(await screen.findByText(STOPPED)).toBeInTheDocument();
      expect(theSwitch()).toHaveAccessibleDescription(/DO_NOT_TRACK is set/);

      await userEvent.click(theSwitch());

      await waitFor(() => expect(core.weekly.on).toBe(!on));
      expect(screen.getByText(STOPPED)).toBeInTheDocument();
    });

  it("goes back to what this machine holds, and says why, when a press cannot be kept", async () => {
    const why = "purlis could not turn the weekly count off: the disk is full";
    open({ weeklyFails: why });
    await ready();
    await userEvent.click(theSwitch());
    expect(await screen.findByText(why)).toBeInTheDocument();
    expect(theSwitch()).toBeChecked();
  });

  it("is never shown as on where it could not be read", async () => {
    const why = "purlis could not read whether the weekly count is on: denied";
    open({ weeklyUnread: why });
    expect(await screen.findByText(why)).toBeInTheDocument();
    expect(theSwitch()).not.toBeChecked();
    expect(theSwitch()).toBeDisabled();
  });

  it("reads again as the window comes to the front", async () => {
    const core = open();
    await ready();
    core.weekly = { on: false, do_not_track: false };
    fireEvent.focus(window);
    await waitFor(() => expect(theSwitch()).not.toBeChecked());
  });
});
