// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A phone's new key waits for a press** (ADR 0136 as amended 2026-12-26): the window's Notice,
 * with its way to the list of phones. The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PhoneShown } from "./bindings";
import { PhoneNewKeyNotice } from "./PhoneNewKeyNotice";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const SAMS: PhoneShown = {
  device: "1",
  name: "Sam's iPhone",
  paired_at: 5,
  last_seen: null,
  linked: true,
  approves: { with: "old_key", until: 1_800_000_000 },
  waiting_key: {
    key: "aa",
    with: "face_id",
    given_at: Math.floor(new Date(2026, 0, 4, 14, 5).getTime() / 1000),
  },
};

function Project() {
  return (
    <div style={{ inlineSize: 720 }}>
      <PhoneNewKeyNotice onOpenPhones={() => undefined} />
    </div>
  );
}

const meta = {
  component: Project,
  beforeEach: () => {
    mockIPC(
      (cmd) => (cmd === "phones_shown" ? { phones: [SAMS], route: null, pairing: null } : null),
      { shouldMockEvents: true },
    );
    return () => clearMocks();
  },
} satisfies Meta<typeof Project>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Tab reaches the way to the list. */
export const Waits: Story = {
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/made a new key/);
    const open = canvas.getByRole("button", { name: "Open paired phones" });
    await userEvent.tab();
    await untilFocused(() => open, "Open paired phones");
    expectFocusInSight();
  },
};
