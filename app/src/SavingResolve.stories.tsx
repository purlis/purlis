// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A save's conflict, settled in a resolve folder off to the side** (#5824 F7): the Notice names
 * the folder and the files, and offers a chat, Continue and Abort. A settings key both machines
 * changed is chosen by its value, this machine's or the remote's, and never marked in the file
 * (#5852).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, userEvent, within } from "storybook/test";
import type { PlaneSaving, SaveResolving } from "./bindings";
import { beginResolveStep, endResolveStep } from "./resolvePress";
import { SaveConflict } from "./SavingResolve";
import { expectFocusInSight, pinnedNow } from "./stories.testkit";

/** The window's time in these stories, and the resolve opened a little before it. */
const AT = "2026-12-22T14:32:00Z";
const NOW = Date.parse(AT);
const OPEN: SaveResolving = {
  folder: "/home/dev/plane/.purlis/resolve",
  keys: [],
  behind: 0,
  since: NOW / 1000 - 12 * 60,
  remade: null,
  waitsOn: [],
  settled: false,
  edited: false,
  chatOpen: false,
};

const RESOLVING: PlaneSaving = {
  stage: "blocked",
  changed: [],
  ahead: 1,
  pr: null,
  request: "pull request",
  blocked: "a resolve is open",
  branch: "main",
  pushes: true,
  behind: 2,
  pushFailed: null,
  live: [],
  conflicts: ["notes.md"],
  conflictKeys: {},
  notice: null,
  mode: "pr",
  modeFrom: "purlis.toml",
  journal: [],
  stoppedBy: "resolve",
  resolving: OPEN,
};

const meta = {
  component: SaveConflict,
  args: { plane: "/home/dev/plane", saving: RESOLVING },
  decorators: [pinnedNow(AT)],
} satisfies Meta<typeof SaveConflict>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A file a person wrote conflicts: Tab reaches the chat, Continue and Abort in turn. */
export const Resolving: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText("/home/dev/plane/.purlis/resolve")).toBeVisible();
    for (const name of ["Resolve in a chat", "Continue", "Abort", "Open terminal in the folder"]) {
      await userEvent.tab();
      await expect(canvas.getByRole("button", { name })).toHaveFocus();
      await expectFocusInSight();
    }
  },
};

/** A save's bring-in conflicted, and no resolve is open: Resolve is offered. */
const OFFERED: PlaneSaving = {
  ...RESOLVING,
  blocked: "the remote's commits conflict with this project's own",
  toResolve: "Press Resolve.",
  stoppedBy: null,
  resolving: null,
};

/** Before the press: what Resolve does, and that saves wait for it. */
export const Offered: Story = {
  args: { saving: OFFERED },
  play: async ({ canvasElement }) => {
    await userEvent.tab();
    await expect(within(canvasElement).getByRole("button", { name: "Resolve" })).toHaveFocus();
    await expectFocusInSight();
  },
};

/** From the press until the folder is ready (#10581): the Notice says so itself. The press is
 *  the project's, so it is put there as another tab of the project would have left it. */
export const Making: Story = {
  args: { plane: "/home/dev/making", saving: OFFERED },
  beforeEach: () => {
    beginResolveStep("/home/dev/making", "start");
    return () => endResolveStep("/home/dev/making", {});
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(
      canvas.getByText(/^Making the resolve folder and bringing 2 commits/),
    ).toBeVisible();
    await expect(canvas.getByRole("button", { name: "Resolve" })).toHaveAttribute(
      "aria-busy",
      "true",
    );
  },
};

/** The remote moved and nobody had edited the folder: it was made again, and says when. */
export const MadeAgain: Story = {
  args: { saving: { ...RESOLVING, resolving: { ...OPEN, remade: NOW / 1000 } } },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText(/Made again at/)).toBeVisible();
  },
};

/** The remote moved and the folder holds edits: they are kept, and Continue keeps them too. */
export const OutOfDate: Story = {
  args: { saving: { ...RESOLVING, resolving: { ...OPEN, behind: 3, edited: true } } },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByText(/out of date: main has 3 commits it does not hold/),
    ).toBeVisible();
  },
};

/** The remote moved and nobody has edited the folder, which is kept: no Continue until a file in
 *  it is settled. */
export const OutOfDateUntouched: Story = {
  args: { saving: { ...RESOLVING, resolving: { ...OPEN, behind: 3 } } },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByText(/Settle the files in it and Continue appears/)).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Continue" })).toBeNull();
    await userEvent.tab();
    await expect(canvas.getByRole("button", { name: "Resolve in a chat" })).toHaveFocus();
    await expectFocusInSight();
  },
};

/** Out of date, and kept as it is while the chat started to settle it is open. */
export const KeptForItsChat: Story = {
  args: { saving: { ...RESOLVING, resolving: { ...OPEN, behind: 3, chatOpen: true } } },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByText(/kept as it is while the chat you started/),
    ).toBeVisible();
  },
};

/** A save made here since the person settled the conflict changes the same lines: one side of a
 *  key is what they settled, and Abort says what it drops. */
export const AgainstWhatYouSettled: Story = {
  args: {
    saving: {
      ...RESOLVING,
      conflicts: ["purlis.toml"],
      conflictKeys: { "purlis.toml": ["sandbox.mode"] },
      resolving: {
        ...OPEN,
        settled: true,
        keys: [{ file: "purlis.toml", key: "sandbox.mode", ours: '"workspace"', theirs: '"off"' }],
      },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByRole("radio", { name: 'What you settled: "off"' })).toBeVisible();
    await expect(canvas.getByText(/Abort drops what you settled/)).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Skip" })).toBeNull();
  },
};

/** Continue met a file the save holds back: that file first. */
export const StoppedByAHeldFile: Story = {
  args: { saving: { ...RESOLVING, resolving: { ...OPEN, waitsOn: ["notes/theme.md"] } } },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText(/notes\/theme\.md is held back/)).toBeVisible();
  },
};

/** Left open since yesterday: it says since when, first. */
export const OpenForADay: Story = {
  args: { saving: { ...RESOLVING, resolving: { ...OPEN, since: NOW / 1000 - 26 * 60 * 60 } } },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText(/^Open since yesterday/)).toBeVisible();
  },
};

/** A settings key both machines changed: one Tab stop, the arrows pick a value. */
export const ResolvingAKey: Story = {
  args: {
    saving: {
      ...RESOLVING,
      conflicts: ["purlis.toml"],
      conflictKeys: { "purlis.toml": ["sandbox.mode"] },
      resolving: {
        ...OPEN,
        keys: [{ file: "purlis.toml", key: "sandbox.mode", ours: '"workspace"', theirs: '"off"' }],
      },
    },
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const group = canvas.getByRole("radiogroup", { name: "sandbox.mode in purlis.toml" });
    const ours = within(group).getByRole("radio", { name: 'This machine\'s: "workspace"' });
    // The group is one Tab stop among the Notice's ways out, wherever it is drawn.
    for (let stop = 0; stop < 6 && document.activeElement !== ours; stop += 1) {
      await userEvent.tab();
    }
    await expect(ours).toHaveFocus();
    await expectFocusInSight();
    await userEvent.keyboard("{ArrowDown}");
    const theirs = within(group).getByRole("radio", { name: 'The remote\'s: "off"' });
    await expect(theirs).toHaveFocus();
    await expect(theirs).toBeChecked();
    await expectFocusInSight();
  },
};
