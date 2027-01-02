// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The title bar's save indicator, waiting on a request** (ADR 0051), and the same while the
 * project could not be fetched (#5824 F8): the pill says it is stale, and its name and tooltip
 * say since when and why. While saves wait on a resolve it says so, and its tooltip where to go
 * (#10581).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, waitFor, within } from "storybook/test";
import type { PlaneSaving } from "./bindings";
import { SaveIndicator, type SaveShown } from "./SavingView";
import { expectFocusInSight } from "./stories.testkit";

const WAITING: PlaneSaving = {
  stage: "pr-open",
  changed: [],
  ahead: 1,
  pr: "https://github.com/acme/plane/pull/7",
  request: "pull request",
  blocked: null,
  branch: "main",
  pushes: true,
  behind: 0,
  pushFailed: null,
  live: [],
  conflicts: [],
  conflictKeys: {},
  notice: null,
  mode: "pr",
  modeFrom: "purlis.toml",
  journal: [],
};

/** The indicator once the standing is read. */
function Shown(props: SaveShown) {
  return <SaveIndicator {...props} />;
}

const meta = {
  component: Shown,
  args: { saving: WAITING, busy: false, onOpen: fn(), onSave: fn() },
} satisfies Meta<typeof Shown>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Waiting on its pull request: Tab lands on the pill, and Enter opens the Saving tab. */
export const Waiting: Story = {
  play: async ({ canvasElement, args }) => {
    const pill = within(canvasElement).getByTestId("save-indicator-where");
    await userEvent.tab();
    await expect(pill).toHaveFocus();
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onOpen).toHaveBeenCalledTimes(1);
  },
};

/** A fetch failed while the request is open: the pill says stale, its name says since when. */
export const Stale: Story = {
  args: {
    saving: {
      ...WAITING,
      stale: {
        since: new Date(2026, 10, 8, 14, 2).getTime() / 1000,
        why: "main could not be fetched: Could not resolve host: github.com",
      },
    },
  },
  play: async ({ canvasElement, args }) => {
    const pill = within(canvasElement).getByTestId("save-indicator-where");
    await expect(pill).toHaveTextContent("· stale");
    await expect(pill).toHaveAccessibleName(/Stale since .*Could not resolve host/);
    await userEvent.tab();
    await expect(pill).toHaveFocus();
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onOpen).toHaveBeenCalledTimes(1);
  },
};

/** Saves that do not reach the team, stopped on files the remote changed too. */
const CONFLICTS: PlaneSaving = {
  ...WAITING,
  stage: "blocked",
  pr: null,
  blocked: "the remote's commits conflict with this project's own",
  toResolve: "Press Resolve.",
  conflicts: ["notes.md", "plan.md"],
};

/** A resolve is offered: the pill says for how many files. */
export const ResolveOffered: Story = {
  args: { saving: CONFLICTS },
  play: async ({ canvasElement }) => {
    const pill = within(canvasElement).getByTestId("save-indicator-where");
    await expect(pill).toHaveTextContent("Resolve: 2 files");
    await userEvent.tab();
    await expect(pill).toHaveFocus();
    await expectFocusInSight();
  },
};

/** A resolve is open: every save waits with it. */
export const ResolveOpen: Story = {
  args: {
    saving: { ...CONFLICTS, blocked: "a resolve is open", toResolve: null, stoppedBy: "resolve" },
  },
  play: async ({ canvasElement }) => {
    const pill = within(canvasElement).getByTestId("save-indicator-where");
    await expect(pill).toHaveTextContent("Blocked: a resolve is open");
    await userEvent.tab();
    await expect(pill).toHaveFocus();
    await expectFocusInSight();
  },
};

const HELD = (certainty: "guess" | "definite"): PlaneSaving => ({
  ...WAITING,
  stage: "saved",
  ahead: 0,
  pr: null,
  secrets: [
    {
      path: "notes/theme.md",
      reason: "value",
      why: "it looks like it holds a secret",
      was: null,
      since: null,
      findings: [
        {
          line: 12,
          kind: certainty === "guess" ? "credential assignment" : "AWS access key",
          certainty,
          shown: "********",
          mark: "mark-12",
          random: false,
        },
      ],
    },
  ],
});

/** A guess is held back: saved, with a calm count, and no red (#10580). */
export const GuessHeldBack: Story = {
  args: { saving: HELD("guess") },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByTestId("save-indicator-where")).toHaveTextContent(
      "1 held back",
    );
  },
};

/** A key is held back: the pill is red and says so (#10580). */
export const KeyHeldBack: Story = {
  args: { saving: HELD("definite") },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByTestId("save-indicator-where")).toHaveTextContent(
      "Key held back",
    );
  },
};

/** An incoming commit changes the held file: the pill is red and names it, guess or not, and the
 *  incoming commits say what they wait on (#10580). */
export const SavesNotShared: Story = {
  args: {
    saving: {
      ...HELD("guess"),
      stage: "blocked",
      blocked: "the remote's commits change `notes/theme.md`, which is held back here",
      behind: 3,
      waitsOn: ["notes/theme.md"],
    },
    onUpdate: fn(),
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    await expect(canvas.getByTestId("save-indicator-where")).toHaveTextContent(
      "Saves not shared: theme.md",
    );
    await userEvent.tab();
    await userEvent.tab();
    await expect(
      canvas.getByRole("button", { name: "Open Saving: 3 incoming, waiting on notes/theme.md" }),
    ).toHaveFocus();
    await expectFocusInSight();
    // Its tooltip is wider than the picture, which would cut it.
    (document.activeElement as HTMLElement | null)?.blur();
    await waitFor(() => expect(document.querySelector('[role="tooltip"]')).toBeNull());
  },
};

/** A save runs, one that Not a secret pressed included (#10580). */
export const SavingNow: Story = {
  args: { saving: HELD("guess"), busy: true },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByTestId("save-indicator-where")).toHaveTextContent(
      "Saving…",
    );
  },
};
