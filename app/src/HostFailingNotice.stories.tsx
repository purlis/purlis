// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The window and its session host are two versions of purlis** (#10478, ADR 0068 §2): the
 * window's Notice where the host says which version it is, and where it is too old to say. Drawn
 * in every cell of the theme matrix, held to axe and dismissed by the keyboard. The core is faked
 * at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { AnotherBuild } from "./bindings";
import { AnotherBuildNotice } from "./HostFailingNotice";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const TWO_VERSIONS: AnotherBuild = {
  window: "0.5.3 (2fd6bb4253)",
  host: "0.5.2 (1f9fb0daac)",
};

/** What the faked core says of the host. */
let said: AnotherBuild = TWO_VERSIONS;

function Notices() {
  return (
    <div style={{ inlineSize: 720 }}>
      <AnotherBuildNotice />
    </div>
  );
}

const meta = {
  component: Notices,
  beforeEach: () => {
    said = TWO_VERSIONS;
    mockIPC((cmd) => (cmd === "session_host_another_build" ? said : null));
    return () => clearMocks();
  },
} satisfies Meta<typeof Notices>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Both versions named**, with Dismiss reached by Tab. */
export const TwoVersions: Story = {
  play: async ({ canvas, userEvent }) => {
    await expect(await canvas.findByText(/its session host is purlis 0\.5\.2/)).toBeVisible();
    await userEvent.tab();
    await untilFocused(() => canvas.queryByRole("button", { name: "Dismiss" }), "on Dismiss");
    expectFocusInSight();
  },
};

/** **A host too old to say its version.** */
export const AnOlderVersion: Story = {
  beforeEach: () => {
    said = { ...TWO_VERSIONS, host: null };
  },
  play: async ({ canvas }) => {
    await expect(await canvas.findByText(/its session host is an older version/)).toBeVisible();
  },
};

/** Dismissed by the keyboard, it is gone: nothing is left to picture. */
export const Dismissed: Story = {
  parameters: { screenshot: false },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByRole("button", { name: "Dismiss" });
    await userEvent.tab();
    await untilFocused(() => canvas.queryByRole("button", { name: "Dismiss" }), "on Dismiss");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.queryByRole("status")).toBeNull());
  },
};
