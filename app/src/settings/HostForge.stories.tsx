// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The forge tokens a machine without Docker holds** (#10267), under its pool's Settings: drawn,
 * held to axe, walked by the keyboard and pictured in every pictured theme cell. The core is faked
 * at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, screen, waitFor, within } from "storybook/test";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import type { HostForgeRow } from "../bindings";
import { forgetPools } from "../pools";
import { expectFocusInSight, tabInto, untilFocused } from "../stories.testkit";
import { HostForge } from "./HostForge";

const GITHUB: HostForgeRow = {
  kind: "github",
  title: "GitHub",
  host: "github.com",
  repos: ["acme/app", "acme/web"],
  held: null,
  create_at: "https://github.com/settings/personal-access-tokens/new",
  tokens_at: "https://github.com/settings/personal-access-tokens",
};
const GITLAB: HostForgeRow = {
  kind: "gitlab",
  title: "GitLab",
  host: "gitlab.com",
  repos: ["acme/site"],
  held: null,
  create_at: "https://gitlab.com/acme/site/-/settings/access_tokens",
  tokens_at: "https://gitlab.com/acme/site/-/settings/access_tokens",
};
const HELD: HostForgeRow = { ...GITHUB, held: ["acme/app"] };

const meta = {
  component: HostForge,
  args: { pool: "box", plane: "/plans/demo" },
  // What the machine holds is a story's `parameters.held`, or why it could not be asked, its
  // `parameters.down`; giving is refused with `parameters.refused`.
  beforeEach: ({ parameters }) => {
    forgetPools();
    mockIPC((cmd) => {
      if (cmd === "native_host_forge") {
        if (parameters.down) throw parameters.down;
        return parameters.held ?? [GITHUB, GITLAB];
      }
      if (cmd === "give_native_host_forge_token") throw parameters.refused;
      if (cmd === "revoke_native_host_forge_token") throw parameters.refused;
      return null;
    });
    return () => clearMocks();
  },
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 640 }}>
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof HostForge>;

export default meta;
type Story = StoryObj<typeof meta>;

/** No token given: each forge says its pushes go through this computer. */
export const NoTokenYet: Story = {
  play: async ({ canvas, userEvent }) => {
    const list = await canvas.findByRole("grid", { name: "Forge tokens on pool box" });
    const github = within(list).getByRole("row", { name: "github.com" });
    await tabInto(() => github);
    expectFocusInSight();
    await userEvent.keyboard("{ArrowRight}");
    await untilFocused(
      () => within(github).getByRole("button", { name: "Give a token: github.com" }),
      "→ reaches Give a token…",
    );
    expectFocusInSight();
  },
};

/** A token held for one repo of two: what it reaches, and what it does not. */
export const HoldsAToken: Story = {
  parameters: { held: [HELD, GITLAB] },
  play: async ({ canvas }) => {
    await expect(
      await canvas.findByText("Chats reach acme/app from the machine itself."),
    ).toBeVisible();
    await expect(canvas.getByText(/^Not acme\/web/)).toBeVisible();
    await expect(canvas.getByRole("button", { name: "Revoke token: github.com" })).toBeVisible();
  },
};

/** The machine did not answer. */
export const NotReached: Story = {
  parameters: { down: "build-box did not answer: the connection timed out." },
  play: async ({ canvas }) => {
    await canvas.findByRole("alert");
    await tabInto(() => canvas.getByRole("button", { name: "Check tokens again" }));
    expectFocusInSight();
  },
};

/** No project is open, so there is no repo to give a token for. */
export const NoProjectOpen: Story = {
  args: { plane: undefined },
  play: async ({ canvas }) => {
    await expect(canvas.getByText(/^Open a project/)).toBeVisible();
  },
};

/** A dialog is drawn over the page, outside the story's frame: the page is pictured. */
const PAGE = { screenshot: "page" };

const giving: NonNullable<Story["play"]> = async ({ canvas, userEvent, parameters }) => {
  const host = parameters.giving as string;
  await userEvent.click(await canvas.findByRole("button", { name: `Give a token: ${host}` }));
  const dialog = await screen.findByRole("dialog", { name: `Give box a token for ${host}` });
  await tabInto(() => within(dialog).getByLabelText("Token"));
  expectFocusInSight();
};

/** Give a token… on GitHub: a fine-grained token, for the project's repos alone. */
export const GivingAGitHubToken: Story = {
  parameters: { ...PAGE, giving: "github.com" },
  play: giving,
};

/** Give a token… on GitLab: a project's own token. */
export const GivingAGitLabToken: Story = {
  parameters: { ...PAGE, giving: "gitlab.com" },
  play: giving,
};

/** A token purlis does not take: why, and the box is empty for another. */
export const TokenRefused: Story = {
  parameters: {
    ...PAGE,
    giving: "github.com",
    refused:
      "the token reaches none of this project's repos on github.com, so nothing was sent to the machine.",
  },
  play: async (context) => {
    await giving(context);
    await context.userEvent.keyboard("not-a-token{Enter}");
    await screen.findByText(/^the token reaches none/);
    const token = screen.getByLabelText("Token");
    await expect(token).toHaveValue("");
    await untilFocused(() => token, "the refusal gives the keyboard back to the box");
  },
};

const askedToRevoke: NonNullable<Story["play"]> = async ({ canvas, userEvent }) => {
  await userEvent.click(await canvas.findByRole("button", { name: "Revoke token: github.com" }));
  const asked = await screen.findByRole("alertdialog", {
    name: "Revoke the token for github.com?",
  });
  await waitFor(() =>
    expect(within(asked).getByRole("button", { name: "Revoke token" })).toBeEnabled(),
  );
};

/** Revoke… asked: pushes there stop at once, and the token stays valid on the forge. */
export const RevokeAsked: Story = {
  parameters: { ...PAGE, held: [HELD] },
  play: askedToRevoke,
};

/** The machine did not say it let the token go: where to delete it instead. */
export const NotRevoked: Story = {
  parameters: { held: [HELD], refused: "build-box did not answer." },
  play: async (context) => {
    await askedToRevoke(context);
    await context.userEvent.click(screen.getByRole("button", { name: "Revoke token" }));
    await context.canvas.findByText("build-box did not answer.");
    await tabInto(() =>
      context.canvas.getByRole("button", { name: "Open your tokens on github.com" }),
    );
    expectFocusInSight();
  },
};
