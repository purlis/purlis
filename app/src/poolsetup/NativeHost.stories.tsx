// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A Linux machine without Docker, added in Pool setup** (#10266): its address asked, its key
 * shown, a refusal and the pool made, drawn, held to axe, walked by the keyboard and pictured in
 * every pictured theme cell. The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { expectFocusInSight, untilFocused } from "../stories.testkit";
import { NativeHost } from "./NativeHost";

const KEY = {
  fingerprint: "SHA256:uNiVztksCsDhcc0u9e8BgrJXVGDmcKqzc4cYbWw2p5M",
  algorithm: "ssh-ed25519",
};

const meta = {
  component: NativeHost,
  args: { onStartChat: () => undefined },
  // Adding is refused where a story's `parameters.refused` says why.
  beforeEach: ({ parameters }) => {
    mockIPC((cmd) => {
      if (cmd === "native_host_key") return KEY;
      if (cmd === "add_native_host") {
        if (parameters.refused) throw parameters.refused;
        return { name: "box", route: "ssh://ada@build-box", fingerprint: KEY.fingerprint };
      }
      if (cmd === "docker_pools") return { pools: [], clusters: [], native: [] };
      return null;
    });
    return () => clearMocks();
  },
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 720 }} className="pool-setup-page">
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof NativeHost>;

export default meta;
type Story = StoryObj<typeof meta>;

type Play = NonNullable<Story["play"]>;

/** Types the machine, by the keyboard alone, and connects to it. */
const connected: Play = async ({ canvasElement, userEvent }) => {
  const canvas = within(canvasElement);
  canvas.getByRole("textbox", { name: "Pool name" }).focus();
  await userEvent.keyboard("box");
  await userEvent.tab();
  await userEvent.keyboard("ada@build-box");
  await userEvent.tab();
  await untilFocused(
    () => canvas.getByRole("button", { name: "Connect" }),
    "Tab goes from the address to Connect",
  );
  expectFocusInSight();
  await userEvent.keyboard("{Enter}");
  await canvas.findByText(KEY.fingerprint);
};

const trusted: Play = async (context) => {
  await connected(context);
  const trust = within(context.canvasElement).getByRole("button", { name: "Trust and add" });
  trust.focus();
  expectFocusInSight();
  await context.userEvent.keyboard("{Enter}");
};

/** Nothing typed yet: Connect waits for both. */
export const Asked: Story = {
  play: async ({ canvas }) => {
    await expect(canvas.getByRole("button", { name: "Connect" })).toBeDisabled();
  },
};

/** The machine's key, to check on the machine before anything is installed. */
export const CheckItsKey: Story = { play: connected };

/** The machine was refused: why, with the key still there to try again. */
export const Refused: Story = {
  parameters: {
    refused: "build-box has no systemd for your account, which keeps purlis running there.",
  },
  play: async (context) => {
    await trusted(context);
    await within(context.canvasElement).findByText(/has no systemd for your account/);
  },
};

/** The pool is made: a chat can start there. */
export const Added: Story = {
  play: async (context) => {
    await trusted(context);
    await within(context.canvasElement).findByText("Pool box is ready");
  },
};
