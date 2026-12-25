// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A pool's profiles to sign in again**: the project's Notice for a pool whose new runner has yet
 * to be signed in on, for one whose sign-ins ended, and for one with both, each with its way to
 * Pools settings. Drawn in every cell of the theme matrix, each held to axe and walked by the
 * keyboard. The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { PoolSignInAgain } from "./bindings";
import { PoolSignInAgainNotice } from "./PoolSignInAgainNotice";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

/** What the faked core lists. */
let listed: PoolSignInAgain[] = [];

function Project() {
  return (
    <div style={{ inlineSize: 720 }}>
      <PoolSignInAgainNotice onOpenPools={() => undefined} />
    </div>
  );
}

const meta = {
  component: Project,
  beforeEach: () => {
    mockIPC((cmd) => (cmd === "pools_sign_in_again" ? listed : null), { shouldMockEvents: true });
    return () => clearMocks();
  },
} satisfies Meta<typeof Project>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Its new runner**: the profiles signed in on the one it replaced. */
export const NewRunner: Story = {
  beforeEach: () => {
    listed = [{ pool: "builds", profiles: ["claude", "work"], ended: [] }];
  },
  play: async ({ canvas }) => {
    await canvas.findByText(/has a new runner/);
  },
};

/** **A sign-in on it ended**: said once, with Pools settings reached by Tab. */
export const SignInEnded: Story = {
  beforeEach: () => {
    listed = [{ pool: "builds", profiles: [], ended: ["claude"] }];
  },
  play: async ({ canvas, userEvent }) => {
    await canvas.findByText(/A sign-in on pool builds ended/);
    const settings = canvas.getByRole("button", { name: "Open Pools settings" });
    await userEvent.tab();
    await untilFocused(() => settings, "Open Pools settings");
    expectFocusInSight();
  },
};

/** **Both at once**: one Notice, with a sentence for each. */
export const Both: Story = {
  beforeEach: () => {
    listed = [{ pool: "builds", profiles: ["codex"], ended: ["claude", "work"] }];
  },
  play: async ({ canvas }) => {
    await canvas.findByText(/Sign-ins on pool builds ended/);
  },
};
