// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The files a save holds back, in the Saving view** (ADR 0141, #10580): a guess in amber with
 * its cost before the press, a key in red whose answer asks once more, two values in one file,
 * the files purlis cannot check, one held for days, and twelve files folded into groups.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import type { SecretAt, SecretFound } from "./bindings";
import { HeldFiles } from "./HeldFiles";
import { expectFocusInSight, pinnedNow } from "./stories.testkit";

const AT = "2026-12-22T14:32:00Z";
const NOW = Date.parse(AT) / 1000;
const DAY = 24 * 60 * 60;

const GUESS: SecretFound = {
  line: 12,
  kind: "credential assignment",
  certainty: "guess",
  shown: "token = ********",
  mark: "mark-guess",
  random: false,
};
const KEY: SecretFound = {
  line: 3,
  kind: "AWS access key",
  certainty: "definite",
  shown: "AKIA********",
  mark: "mark-key",
  random: false,
};
const file = (path: string, findings: SecretFound[], over: Partial<SecretAt> = {}): SecretAt => ({
  path,
  reason: "value",
  why: "it looks like it holds a secret",
  was: null,
  since: NOW - 60,
  findings,
  ...over,
});
const THEME = file("notes/theme.md", [GUESS]);
const DEPLOY = file("config/deploy.env", [KEY]);
const LINK = file("memory/team.md", [], { reason: "link", why: "it is a link" });

const meta = {
  component: HeldFiles,
  args: {
    plane: "/home/dev/plane",
    secrets: [THEME],
    saving: { mode: "push", branch: "main", request: "pull request" },
    stuck: false,
    busy: false,
    onSaid: fn(),
  },
  decorators: [pinnedNow(AT)],
} satisfies Meta<typeof HeldFiles>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A guess: Tab reaches Open the file, then Not a secret. */
export const AGuess: Story = {
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    for (const name of ["Open the file", "Not a secret"]) {
      await userEvent.tab();
      await expect(canvas.getByRole("button", { name })).toHaveFocus();
      await expectFocusInSight();
    }
  },
};

/** A key, in red: its answer has an ellipsis, since it asks once more. */
export const AKey: Story = {
  args: { secrets: [DEPLOY] },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getByRole("button", { name: "Not a secret…" }),
    ).toBeVisible();
  },
};

/** The second confirmation, by the keyboard: it starts on Cancel, and Escape closes it. */
export const AsksOnceMore: Story = {
  args: { secrets: [DEPLOY] },
  // The dialog is drawn outside the story's frame, so the picture is of the page.
  parameters: { screenshot: "page" },
  play: async ({ canvasElement }) => {
    const page = within(canvasElement.ownerDocument.body);
    await userEvent.tab();
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await page.findByRole("alertdialog", { name: "Save this key as not a secret?" });
    await expect(page.getByRole("button", { name: "Cancel" })).toHaveFocus();
    await expectFocusInSight();
    await userEvent.keyboard("{Escape}");
    await expect(page.queryByRole("alertdialog")).toBeNull();
    await userEvent.keyboard("{Enter}");
    await page.findByRole("alertdialog", { name: "Save this key as not a secret?" });
  },
};

/** A guess that looks random, and one purlis cannot point to: both ask once more. */
export const RandomAndNowhere: Story = {
  args: {
    secrets: [
      file("notes/api.md", [{ ...GUESS, shown: "api_key = ********", random: true }]),
      file("docs/login.md", [{ ...GUESS, line: null, shown: "client_secret = ********" }]),
    ],
  },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).getAllByRole("button", { name: "Not a secret…" }),
    ).toHaveLength(2);
  },
};

/** Two values in one file, each with its own answer, and a key makes the file red. */
export const TwoValues: Story = {
  args: {
    secrets: [
      file("docs/setup.md", [
        { ...GUESS, line: 8, mark: "mark-8" },
        { ...KEY, line: 31, mark: "mark-31" },
      ]),
    ],
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    for (const name of ["Open the file", "Not a secret: line 8", "Not a secret…: line 31"]) {
      await userEvent.tab();
      await expect(canvas.getByRole("button", { name })).toHaveFocus();
      await expectFocusInSight();
    }
  },
};

/** Files purlis cannot check: each says why, and none has Not a secret. */
export const CannotCheck: Story = {
  args: {
    secrets: [
      file(".purlis-scan-allow.toml", [], { reason: "allowlist" }),
      LINK,
      file("notes/shared/plan.md", [], { reason: "outside" }),
      file("data/export.csv", [], { reason: "unreadable" }),
    ],
  },
  play: async ({ canvasElement }) => {
    await expect(
      within(canvasElement).queryByRole("button", { name: /Not a secret/ }),
    ).not.toBeInTheDocument();
  },
};

/** Held for twelve days: it says so. */
export const HeldForDays: Story = {
  args: { secrets: [{ ...THEME, since: NOW - 12 * DAY }] },
  play: async ({ canvasElement }) => {
    await expect(within(canvasElement).getByText(/Held back 12 days ago\./)).toBeVisible();
  },
};

/** From six files on: the key stays open on top, and the rest open from their groups. */
export const ManyFiles: Story = {
  args: {
    secrets: [
      ...["api", "colours", "hosting", "launch", "links", "setup", "theme", "vendors"].map((name) =>
        file(`notes/${name}.md`, [GUESS], { since: NOW - 9 * DAY }),
      ),
      LINK,
      DEPLOY,
    ],
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const group = canvas.getByRole("button", { name: /May hold a credential · 8 files/ });
    group.focus();
    await userEvent.keyboard("{Enter}");
    await expect(canvas.getByRole("button", { name: /notes\/colours\.md/ })).toBeVisible();
    await expect(group).toHaveFocus();
    await expectFocusInSight();
  },
};
