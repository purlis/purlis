// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The lock warning on a chat's pane** (G12b, #7208): the forge route was given to the chat's run
 * for a repo whose lock has a gap the person has not accepted, and this is the day's first chat to
 * be given it. It names each open gap, says the chat goes on, and offers the accept press, the
 * way to Settings › Project › Repo locks and Dismiss. Drawn in every cell of the theme matrix, at
 * a pane's width. The core is faked at its command boundary. Its baselines, in Chromium and
 * WebKit, are drawn by a pull request's `stories` run, never by hand (#7659).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { RepoUnlocked } from "./bindings";
import { LockOpenWarnings, OPEN_REPO_LOCKS, acceptSaid } from "./LockOpenNotice";
import { DEPLOY_KEYS_SAYS, gapOf } from "./settings/lockRows.testkit";
import { expectFocusInSight, untilFocused } from "./stories.testkit";

const OPEN: RepoUnlocked = {
  forge: "github",
  host: "github.com",
  repo: "acme/api",
  open: [gapOf(DEPLOY_KEYS_SAYS, false)],
  can_accept: true,
  warn: true,
};

function Pane({ unlocked }: { unlocked: readonly RepoUnlocked[] }) {
  return (
    <div style={{ inlineSize: 720 }}>
      <LockOpenWarnings plane="/home/op/project" session={3} unlocked={unlocked} />
    </div>
  );
}

const meta = {
  component: Pane,
  args: { unlocked: [OPEN] },
  beforeEach: ({ parameters }) => {
    const asked = (parameters.asked as string[] | undefined) ?? [];
    mockIPC((cmd) => {
      if (cmd === "lock_gap_accept") {
        asked.push(cmd);
        return [];
      }
      return null;
    });
    return () => clearMocks();
  },
} satisfies Meta<typeof Pane>;

export default meta;
type Story = StoryObj<typeof meta>;

const ASKED: string[] = [];

/** **A repo not fully locked**: its gap, the accept press reached and pressed by the keyboard. */
export const OneOpenGap: Story = {
  parameters: { asked: ASKED },
  play: async ({ canvas, userEvent }) => {
    await expect(canvas.getByText(/The forge does not fully lock acme\/api/)).toBeVisible();
    await expect(canvas.getByText(/A new write deploy key reopens this\./)).toBeVisible();
    const accept = canvas.getByRole("button", { name: acceptSaid(OPEN) });
    await userEvent.tab();
    await untilFocused(() => accept, "Tab reaches the accept press");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(ASKED).toContain("lock_gap_accept"));
  },
};

/** **A repo whose id the forge did not give**: no accept, only the way to Repo locks. */
export const NoAcceptWithoutTheReposId: Story = {
  args: { unlocked: [{ ...OPEN, can_accept: false }] },
  play: async ({ canvas }) => {
    await expect(canvas.queryByRole("button", { name: acceptSaid(OPEN) })).toBeNull();
    await expect(canvas.getByRole("button", { name: OPEN_REPO_LOCKS })).toBeVisible();
  },
};
