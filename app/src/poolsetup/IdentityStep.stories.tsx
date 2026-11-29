// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **Pool setup's Forge sign-in step** (#8244): signed out, signed in, skipped and on a host purlis
 * knows no forge at, drawn, held to axe, walked by the keyboard and pictured in every pictured
 * theme cell. The core is faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, within } from "storybook/test";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { PoolSetupStep } from "../bindings";
import { expectFocusInSight, untilFocused } from "../stories.testkit";
import { IdentityStep } from "./IdentityStep";

const SIGNED_OUT: PoolSetupStep = {
  took_ms: null,
  id: "identity",
  name: "Forge sign-in",
  state: "current",
  line: null,
  findings: [
    "You aren't signed in to github.com, so gh and git push won't work in a chat on the pool.",
  ],
  next: {
    id: "sign-in-to-forge",
    label: "Sign in to github.com",
    does: "Signs you in to github.com, as Settings › Accounts does. Chats on the pool use that sign-in, and its token stays on this machine.",
    command: null,
    url: null,
  },
  skippable: true,
  also: null,
  parts: [],
  admin: null,
  undo: null,
  prefill: null,
  see: null,
  other: null,
  machine: null,
  cause: null,
  checks: [],
  forge: { kind: "github", host: "github.com" },
};

const meta = {
  component: IdentityStep,
  args: {
    step: SIGNED_OUT,
    pool: "dev-box",
    plane: "p",
    changed: () => undefined,
    onNext: () => undefined,
  },
  beforeEach: () => {
    mockIPC(() => null);
  },
  decorators: [
    (Story) => (
      <div style={{ maxWidth: 720 }} className="pool-setup-page">
        <Story />
      </div>
    ),
  ],
} satisfies Meta<typeof IdentityStep>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Signed out: Sign in, run in place, with a token and Skip for now beside it. */
export const SignedOut: Story = {
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    await expect(canvas.queryByText(/GitHub App/)).toBeNull();
    const signIn = canvas.getByRole("button", { name: "Sign in to github.com" });
    signIn.focus();
    await untilFocused(() => signIn, "Sign in to github.com");
    await expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Sign in with a token…" }),
      "Sign in with a token…",
    );
    await expectFocusInSight();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Skip for now" }), "Skip for now");
    await expectFocusInSight();
  },
};

/** Signed in: done, with the account chats on the pool use. */
export const SignedIn: Story = {
  args: {
    step: {
      ...SIGNED_OUT,
      state: "done",
      line: "octocat on github.com",
      findings: [],
      next: null,
      forge: null,
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText(/octocat on github\.com/)).toBeVisible();
    const go = canvas.getByRole("button", { name: "Continue to Try it" });
    go.focus();
    await untilFocused(() => go, "Continue to Try it");
    await expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Open accounts" }),
      "Open accounts",
    );
    await expectFocusInSight();
  },
};

/** Skipped: what that means in a chat, and the way back. */
export const Skipped: Story = {
  args: { step: { ...SIGNED_OUT, state: "skipped", findings: [], next: null } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("You skipped this for now")).toBeVisible();
    const now = canvas.getByRole("button", { name: "Set it up now" });
    now.focus();
    await untilFocused(() => now, "Set it up now");
    await expectFocusInSight();
  },
};

/** Repos on a host purlis knows no forge at: what to declare, and Check again. */
export const UnknownHost: Story = {
  args: {
    step: {
      ...SIGNED_OUT,
      forge: null,
      findings: [
        "Your repos are on bitbucket.org, and purlis knows no forge there, so it can't sign you in to it. If bitbucket.org is a GitHub Enterprise Server or a GitLab, add it in Settings › Forges, then check again. Or skip this for now.",
      ],
      next: {
        id: "check-again",
        label: "Check again",
        does: "Reads your forge accounts again. It changes nothing.",
        command: null,
        url: null,
      },
    },
  },
  play: async ({ canvasElement, userEvent }) => {
    const canvas = within(canvasElement);
    const again = canvas.getByRole("button", { name: "Check again" });
    again.focus();
    await untilFocused(() => again, "Check again");
    await expectFocusInSight();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Skip for now" }), "Skip for now");
    await expectFocusInSight();
  },
};
