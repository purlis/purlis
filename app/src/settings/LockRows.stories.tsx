// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Settings › Project › Repo locks** (G12a, #7208): a fold per repo a chat works in, in each of
 * the four states, on GitHub and on GitLab, and the group with no repo yet. Drawn, held to axe,
 * walked by the keyboard and pictured in every pictured theme cell
 * (`docs/component-stories.md`). The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { LockRow } from "../bindings";
import { expectFocusInSight, untilFocused } from "../stories.testkit";
import { SettingGroup } from "./components";
import { LiveRow } from "./SettingsTab";
import {
  ACCEPT_GAP,
  lockRowsSetting,
  NO_REPO_YET,
  STATE_SAID,
  STATE_SAYS,
  NO_LONGER_READ,
  WITHDRAW_ALL,
  WITHDRAW_GAP,
} from "./lockRows";
import {
  cannotRead,
  DEPLOY_KEYS_SAYS,
  deployKeysAccepted,
  deployKeysReopened,
  GITLAB_TAGS_REFUSED,
  locked,
  lockedExcept,
  NO_ACCOUNT_CHOSEN,
  notLocked,
  notLockedByDeployKeys,
  notLockedPersonBypasses,
  notRead,
} from "./lockRows.testkit";

/** The Repo locks group as Settings › Project draws it, in the project `p1`. */
function RepoLocks() {
  return (
    <SettingGroup
      label="Repo locks"
      help="Whether each repo's forge stops a chat that acts with your sign-in from changing its protected branches and tags."
    >
      <LiveRow setting={lockRowsSetting("p1")} />
    </SettingGroup>
  );
}

const meta = {
  component: RepoLocks,
  // What the core answers: a story's `parameters.rows`, none by default.
  beforeEach: ({ parameters }) => {
    const rows = (parameters.rows as LockRow[] | undefined) ?? [];
    const accepted = (parameters.accepted as LockRow[] | undefined) ?? rows;
    const withdrawn = (parameters.withdrawn as LockRow[] | undefined) ?? rows;
    mockIPC((cmd) => {
      if (cmd === "lock_shown") return rows;
      if (cmd === "lock_gap_accept") return accepted;
      if (cmd === "lock_gap_withdraw") return rows;
      if (cmd === "lock_acceptances_withdraw_all") return withdrawn;
      return null;
    });
    return () => clearMocks();
  },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 720 }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof RepoLocks>;

export default meta;
type Story = StoryObj<typeof meta>;

/**
 * **Each state, on both forges**: a GitHub repo locked, a GitLab one locked but for the person's
 * own bypass, a GitHub one not fully locked (open), a GitLab one not fully locked that the
 * person's sign-in can bypass too (open), a GitLab one whose protected tags a Developer cannot
 * read (open, with why), and a GitHub one no account serves, whose lock is not read (open, with
 * why). Tab reaches the first fold; Enter opens it and says why it is locked; Tab walks on to the
 * next.
 */
export const EachState: Story = {
  parameters: {
    rows: [
      locked("github", "acme/web"),
      lockedExcept("gitlab", "acme/app"),
      notLocked("github", "acme/api"),
      notLockedPersonBypasses("gitlab", "acme/site"),
      cannotRead("gitlab", "acme/docs"),
      notRead("github", "acme/tools"),
    ],
  },
  play: async ({ canvas, userEvent }) => {
    const group = await canvas.findByRole("region", { name: "Repo locks" });
    const web = await within(group).findByRole("button", { name: /acme\/web/ });
    await expect(web).toHaveAttribute("aria-expanded", "false");
    await expect(within(group).getByText(GITLAB_TAGS_REFUSED)).toBeVisible();
    await expect(within(group).getByText(STATE_SAYS.not_locked)).toBeVisible();
    await expect(within(group).getByText(STATE_SAYS.not_locked_bypass)).toBeVisible();
    await expect(within(group).getByText(NO_ACCOUNT_CHOSEN.github)).toBeVisible();
    await userEvent.tab();
    await untilFocused(() => web, "Tab reaches acme/web's fold");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(web).toHaveAttribute("aria-expanded", "true"));
    await expect(within(group).getByText(STATE_SAYS.locked)).toBeVisible();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(web).toHaveAttribute("aria-expanded", "false"));
    await userEvent.tab();
    await untilFocused(
      () => within(group).getByRole("button", { name: /acme\/app/ }),
      "Tab walks on to acme/app's fold",
    );
    expectFocusInSight();
  },
};

/** **No repo yet**: no repo is confirmed for a clone of the project, so there is no row, and it says so. */
export const NoRepoYet: Story = {
  play: async ({ canvas }) => {
    const group = await canvas.findByRole("region", { name: "Repo locks" });
    await expect(await within(group).findByText(NO_REPO_YET)).toBeVisible();
    await expect(within(group).queryByRole("button")).toBeNull();
  },
};

/**
 * **Accept this gap for this repo** (G12b): a GitHub repo every write deploy key can bypass, a gap
 * that says how many keys there are today and that a new one reopens it. The keyboard reaches the
 * accept press and presses it; the row then reads locked with the gap accepted, and its Withdraw
 * is next.
 */
export const AcceptAGap: Story = {
  parameters: { rows: [notLockedByDeployKeys()], accepted: [deployKeysAccepted()] },
  play: async ({ canvas, userEvent }) => {
    const group = await canvas.findByRole("region", { name: "Repo locks" });
    await expect(await within(group).findByText(DEPLOY_KEYS_SAYS)).toBeVisible();
    const accept = within(group).getByRole("button", { name: ACCEPT_GAP });
    await userEvent.click(within(group).getByRole("button", { name: /acme\/app/ }));
    await userEvent.click(within(group).getByRole("button", { name: /acme\/app/ }));
    await userEvent.tab();
    await untilFocused(() => accept, "Tab reaches the accept press");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(await within(group).findByText(STATE_SAID.locked_except)).toBeVisible();
    await expect(within(group).getByRole("button", { name: WITHDRAW_GAP })).toBeVisible();
  },
};

/**
 * **Every acceptance kept, and Withdraw all** (#9507): a GitHub repo whose deploy-key gap the
 * person accepted, and a third write deploy key added since. The gap reads open again, and the old
 * acceptance is still listed, open, saying the lock no longer reads it. The keyboard reaches
 * Withdraw all and presses it; the list goes.
 */
export const KeptAcceptances: Story = {
  parameters: { rows: [deployKeysReopened()], withdrawn: [notLockedByDeployKeys()] },
  play: async ({ canvas, userEvent }) => {
    const group = await canvas.findByRole("region", { name: "Repo locks" });
    await expect(await within(group).findByText(NO_LONGER_READ, { exact: false })).toBeVisible();
    const withdrawAll = within(group).getByRole("button", { name: WITHDRAW_ALL });
    withdrawAll.focus();
    await untilFocused(() => withdrawAll, "Withdraw all takes the focus");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(within(group).queryByRole("list", { name: "Your acceptances" })).toBeNull(),
    );
  },
};
