// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The workspace's repos in the Saving view, where the secret scan's allowlist changed** (ADR
 * 0141, #10580): no save takes that edit, so a repo with nothing else to save offers no Save and
 * says how to keep it, and one with other files counts only those.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, within } from "storybook/test";
import type { RepoSaving } from "./bindings";
import { RepoRows } from "./SavingView";

const repo = (name: string, over: Partial<RepoSaving>): RepoSaving => ({
  name,
  mode: "push",
  modeFrom: "charter.toml",
  autosave: false,
  stage: "changed",
  branch: "main",
  changed: 0,
  held: 0,
  ahead: 0,
  pr: null,
  request: "pull request",
  blocked: null,
  pushes: true,
  target: null,
  ownBranch: false,
  ...over,
});

const meta = {
  component: RepoRows,
  args: { workspace: "alpha", repos: [], busy: false, onSave: fn() },
} satisfies Meta<typeof RepoRows>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Only the allowlist changed in `api`; `web` has two files beside it. */
export const AllowlistEditHeld: Story = {
  args: {
    repos: [repo("api", { changed: 1, held: 1 }), repo("web", { changed: 3, held: 1 })],
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(await canvas.findByRole("button", { name: "Save api" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await expect(canvas.getByRole("button", { name: "Save web" })).not.toHaveAttribute(
      "aria-disabled",
    );
  },
};
