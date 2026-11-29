// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Agent identity** (#4485): every state a person meets the tab in since One login (#8244), where
 * an identity set up before is only seen and removed. Drawn, held to axe and pictured in every
 * pictured theme cell. The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { IdentitiesShown, IdentityRow, IdentityStand } from "./bindings";
import { AgentIdentityTab } from "./AgentIdentityTab";

const NONE: IdentitiesShown = {
  rows: [],
  pending: [],
  owners: [{ name: "acme", personal: false }],
  personas: ["steward", "reviewer", "writer"],
};

const ROW: IdentityRow = {
  host: "github.com",
  app: "Iv23liExample",
  personas: ["steward", "reviewer"],
  acts_as: "acme-purlis-agent",
  repos: 12,
  settings_page: "https://github.com/organizations/acme/settings/apps/acme-purlis-agent",
  trouble: null,
  by_hand: false,
};

const STAND: IdentityStand = {
  acts_as: "acme-purlis-agent",
  owner: "acme",
  installed: true,
  workflows: false,
  install_page: "https://github.com/apps/acme-purlis-agent/installations/new",
  settings_page: "https://github.com/organizations/acme/settings/apps/acme-purlis-agent",
};

function answers(shown: IdentitiesShown, more: Record<string, unknown> = {}) {
  mockIPC((cmd) => {
    if (cmd === "agent_identities") return shown;
    if (cmd in more) {
      const said = more[cmd];
      return typeof said === "function" ? (said as () => unknown)() : said;
    }
    return new Promise(() => {});
  });
}

const meta: Meta<typeof AgentIdentityTab> = {
  title: "Views/Agent identity",
  component: AgentIdentityTab,
  args: { plane: "p" },
};
export default meta;
type Story = StoryObj<typeof AgentIdentityTab>;

const PENDING = { app: "Iv23liExample", stand: STAND, trouble: null };

export const Reading: Story = {
  beforeEach: () => mockIPC(() => new Promise(() => {})),
};

export const ReadRefused: Story = {
  beforeEach: () => mockIPC(() => Promise.reject("The project's settings file doesn't parse.")),
};

export const NothingSetUp: Story = { beforeEach: () => answers(NONE) };

export const Unfinished: Story = { beforeEach: () => answers({ ...NONE, pending: [PENDING] }) };

export const SetUp: Story = { beforeEach: () => answers({ ...NONE, rows: [ROW] }) };

export const GitHubCouldNotConfirm: Story = {
  beforeEach: () =>
    answers({
      ...NONE,
      rows: [
        {
          ...ROW,
          acts_as: null,
          repos: null,
          settings_page: null,
          trouble: "This machine holds no key for this App, so purlis can't check it.",
        },
      ],
    }),
};

export const WrittenByHand: Story = {
  beforeEach: () =>
    answers({
      ...NONE,
      rows: [{ ...ROW, by_hand: true, acts_as: null, repos: null, settings_page: null }],
    }),
};

export const RemoveAsksFirst: Story = {
  beforeEach: () => answers({ ...NONE, rows: [ROW] }),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    (await page.findByRole("button", { name: "Remove" })).focus();
    await userEvent.keyboard("{Enter}");
    const body = within(document.body);
    await body.findByRole("alertdialog");
    await userEvent.keyboard("{Escape}");
    await expect(body.queryByRole("alertdialog")).toBeNull();
  },
};

export const Removed: Story = {
  beforeEach: () =>
    answers(
      { ...NONE, rows: [ROW] },
      {
        agent_identity_remove: { settings_page: ROW.settings_page },
      },
    ),
  play: async ({ canvasElement }) => {
    const page = within(canvasElement);
    await userEvent.click(await page.findByRole("button", { name: "Remove" }));
    const dialog = within(await within(document.body).findByRole("alertdialog"));
    await userEvent.click(dialog.getByRole("button", { name: "Remove" }));
    await page.findByRole("button", { name: "Delete it on GitHub" });
  },
};
