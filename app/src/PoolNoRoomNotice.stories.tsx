// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A pool's runner with no room**: the project's Notice for a pool whose disk had no room for a
 * send of code or a chat's start, with what holds the disk and without, where an older runner did
 * not say, each with its way to the pool. Drawn in every cell of the theme matrix, each held to
 * axe and walked by the keyboard. The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PoolNoRoom } from "./bindings";
import { PoolNoRoomNotice } from "./PoolNoRoomNotice";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

/** What the faked core lists. */
let listed: PoolNoRoom[] = [];

function Project() {
  return (
    <div style={{ inlineSize: 720 }}>
      <PoolNoRoomNotice onOpenPool={() => undefined} />
    </div>
  );
}

const meta = {
  component: Project,
  beforeEach: () => {
    mockIPC((cmd) => (cmd === "pools_no_room" ? listed : null), { shouldMockEvents: true });
    return () => clearMocks();
  },
} satisfies Meta<typeof Project>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **What holds the disk**, with the pool reached by Tab. */
export const WithItsHolders: Story = {
  beforeEach: () => {
    listed = [
      {
        pool: "builds",
        said: "No room on builds: 2 GB free. Branch folders hold 310 GB, caches 12 GB.",
        refusal: 1,
      },
    ];
  },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/Branch folders hold 310 GB/);
    const open = canvas.getByRole("button", { name: "Open pool" });
    await userEvent.tab();
    await untilFocused(() => open, "Open pool");
    expectFocusInSight();
  },
};

/** **An older runner**: only how much is free. */
export const OlderRunner: Story = {
  beforeEach: () => {
    listed = [{ pool: "builds", said: "No room on builds: 2 GB free.", refusal: 1 }];
  },
  play: async ({ canvas }) => {
    await canvas.findByText("No room on builds: 2 GB free.");
  },
};
