// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A pool's disk that is low** (#10756): the window's Notice of it, low with older runners holding
 * the most, almost full on a disk two pools share, and low as it was read before the pool's link
 * went, each with its way out. Drawn in every cell of the theme matrix, each held to axe and walked
 * by the keyboard. The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PoolDiskLow } from "./bindings";
import { PoolDiskNotice } from "./PoolDiskNotice";
import { forgetTheReads } from "./reads";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const LOW: PoolDiskLow = {
  pools: ["builds"],
  said: "Disk is low on builds: 21 GB free. Older runners hold 180 GB.",
  almost_full: false,
  older: true,
  pool: "builds",
  fall: 1,
  at: null,
};

/** What the faked core lists, as it is asked. */
let listed: () => PoolDiskLow = () => LOW;

function Project() {
  return (
    <div style={{ inlineSize: 720 }}>
      <PoolDiskNotice onOpenPool={() => undefined} />
    </div>
  );
}

const meta = {
  component: Project,
  beforeEach: () => {
    forgetTheReads();
    mockIPC((cmd) => (cmd === "pools_disk" ? { pools: [], low: [listed()] } : null), {
      shouldMockEvents: true,
    });
    return () => clearMocks();
  },
} satisfies Meta<typeof Project>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Low**, with the older runners that hold the most reached by Tab. */
export const Low: Story = {
  beforeEach: () => {
    listed = () => LOW;
  },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/Older runners hold 180 GB/);
    const show = canvas.getByRole("button", { name: "Show older runners" });
    await userEvent.tab();
    await untilFocused(() => show, "Show older runners");
    expectFocusInSight();
  },
};

/** **Almost full**, on a disk two pools share: one Notice names both. */
export const AlmostFull: Story = {
  beforeEach: () => {
    listed = () => ({
      ...LOW,
      pools: ["builds", "nightly"],
      said: "Disk is almost full on builds and nightly: 3 GB free. Build outputs hold 298 GB.",
      almost_full: true,
      older: false,
      fall: 2,
    });
  },
  play: async ({ canvas }) => {
    await canvas.findByText(/builds and nightly: 3 GB free/);
    canvas.getByRole("button", { name: "Open pool" });
  },
};

/** **Low as it was read last**, before the pool's link went: it says when. */
export const ReadBefore: Story = {
  beforeEach: () => {
    listed = () => ({ ...LOW, at: new Date(Date.now() - 40 * 60_000 - 5_000).toISOString() });
  },
  play: async ({ canvas }) => {
    await canvas.findByText(/Read 40 minutes ago\./);
  },
};
