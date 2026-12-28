// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **`purlis` in your terminal** (#10582): first run's row, offered, waiting for macOS, refused and
 * done, and the one entry in Notices on a machine already set up. The core is faked at its command
 * boundary, so no password dialog opens.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearAnnouncer } from "react-aria/private/live-announcer/LiveAnnouncer";
import { expect, waitFor } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { CliOnPath, OnboardingProgress } from "./bindings";
import { forgetDismissals } from "./dismissals";
import { PurlisOnPathNotice, PurlisOnPathRow } from "./PurlisOnPath";
import { forgetOnPath } from "./terminalPath";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const INSTALL = { name: "Install purlis command in PATH" };

function Page({ entry = false }: { entry?: boolean }) {
  return (
    <div style={{ inlineSize: 720 }}>{entry ? <PurlisOnPathNotice /> : <PurlisOnPathRow />}</div>
  );
}

const meta = {
  component: Page,
  beforeEach: ({ parameters }) => {
    let at: CliOnPath = { found: null, unavailable: null };
    mockIPC((cmd) => {
      if (cmd === "cli_on_path") return at;
      if (cmd === "install_cli_on_path") {
        if (parameters.ends === "waiting") return new Promise(() => undefined);
        if (parameters.ends === "closed")
          throw "purlis is not on your PATH: the password dialog was closed.";
        at = { found: "/usr/local/bin/purlis", unavailable: null };
        return "On PATH";
      }
      if (cmd === "onboarding_progress")
        return {
          step: "welcome",
          door: null,
          signing_in: false,
          git_missing: false,
          made: null,
          finished_once: true,
        } satisfies OnboardingProgress;
      if (cmd === "recent_planes") return { planes: [], dropped: [], forgetful: null };
      if (cmd === "seen_on_this_machine") return false;
      return null;
    });
    return () => {
      forgetOnPath();
      forgetDismissals();
      clearMocks();
    };
  },
} satisfies Meta<typeof Page>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Offered**: the button, reached by the keyboard. */
export const Offered: Story = {
  play: async ({ canvas, userEvent }) => {
    await canvas.findByRole("button", INSTALL);
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", INSTALL), "Tab reaches the install");
    expectFocusInSight();
  },
};

/** **Pressed**: macOS has its password dialog open. */
export const WaitingForMacOS: Story = {
  parameters: { ends: "waiting" },
  play: async ({ canvas, userEvent }) => {
    const install = await canvas.findByRole("button", INSTALL);
    await userEvent.click(install);
    await expect(await canvas.findByText("Waiting for macOS…")).toBeVisible();
    // The button shows its press at work only once that has lasted (#10789).
    await waitFor(() => expect(install).toHaveAttribute("data-pending"));
  },
};

/** **The dialog was closed**: nothing changed, and the button is still there. */
export const DialogClosed: Story = {
  parameters: { ends: "closed" },
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(await canvas.findByRole("button", INSTALL));
    await expect(await canvas.findByText(/the password dialog was closed/)).toBeVisible();
  },
};

/**
 * **Done**: where it is, in place of the button. React Aria announces a press that lasted by
 * reference to the button and keeps that on the page for seven seconds, so on a slow machine it
 * would name a button that has gone: it is cleared before axe looks (`.storybook/at-rest.setup.ts`).
 */
export const Installed: Story = {
  play: async ({ canvas, userEvent }) => {
    await userEvent.click(await canvas.findByRole("button", INSTALL));
    await expect(await canvas.findByText("/usr/local/bin/purlis")).toBeVisible();
    clearAnnouncer("assertive");
  },
};

/** **On a machine already set up**: one entry in Notices, with the install and Dismiss. */
export const InNotices: Story = {
  args: { entry: true },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/Your terminal does not find the/);
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", INSTALL), "Tab reaches the install");
    expectFocusInSight();
  },
};
