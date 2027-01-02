// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a save held back, in Notices** (ADR 0141, #10580): one entry for each file, red for a
 * key and amber for a guess, one Continue waits on, one every push waits on, a large file, and
 * what a Not a secret did, with its way back. And the one entry for an open resolve, new and a
 * day old (#10581).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, userEvent, within } from "storybook/test";
import type { AlertRow } from "./bindings";
import { InboxAlerts } from "./InboxAlerts";
import { NoticeList } from "./Notice";
import { expectFocusInSight, pinnedNow } from "./stories.testkit";

const PLANE = "/home/dev/plane";
const AT = "2026-12-22T14:32:00Z";
const NOW = Date.parse(AT) / 1000;

const held = (path: string, severity: string, detail: string): AlertRow => ({
  severity,
  subject: "held file",
  detail,
  workspaces: [],
  since: NOW - 120,
  way: { kind: "held-file", path, title: `${path.split("/").at(-1)} held back` },
});
const REST = "The rest of the project saves without it.";
const KEY = held(
  "config/deploy.env",
  "bad",
  `config/deploy.env, line 3, holds an AWS access key. ${REST}`,
);
const GUESS = held(
  "notes/theme.md",
  "warn",
  `notes/theme.md, line 12, may hold a credential. ${REST}`,
);
const MARKED: AlertRow = {
  severity: "warn",
  subject: "not a secret",
  detail:
    "Everyone with access to the project can read the value in notes/theme.md now. If it was real, revoke it: removing the entry does not take the value back.",
  workspaces: [],
  since: NOW - 120,
  way: {
    kind: "not-a-secret",
    id: "id-1",
    title: "theme.md saved as not a secret",
    path: "notes/theme.md",
    saved: true,
  },
};

const resolveOpen = (since: number): AlertRow => ({
  severity: "bad",
  subject: "save",
  detail: "",
  workspaces: [],
  since,
  way: { kind: "open-resolve", files: 2 },
});

/** The project's alerts in a list of Notices, as the Notices view draws them. */
function TheAlerts({ rows, onSaving }: { rows: AlertRow[]; onSaving: () => void }) {
  return (
    <div style={{ inlineSize: 560 }}>
      <NoticeList>
        <InboxAlerts
          plane={PLANE}
          reading={{ at: "read", planes: [{ plane: PLANE, alerts: rows, stopped: null }] }}
          machine={[]}
          elsewhere={[]}
          does={{
            openSettings: () => {},
            openProject: () => {},
            openSaving: onSaving,
            reread: () => {},
            openInboxOf: () => {},
          }}
        />
      </NoticeList>
    </div>
  );
}

const meta = {
  component: TheAlerts,
  args: { rows: [KEY, GUESS], onSaving: fn() },
  decorators: [pinnedNow(AT)],
} satisfies Meta<typeof TheAlerts>;

export default meta;
type Story = StoryObj<typeof meta>;

/** A key and a guess: each leads to Saving, by the keyboard. */
export const HeldFiles: Story = {
  play: async ({ canvasElement, args }) => {
    const [first] = await within(canvasElement).findAllByRole("button", { name: "Go to Saving" });
    first.focus();
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onSaving).toHaveBeenCalledTimes(1);
  },
};

/** Continue of an open resolve waits on the file. */
export const ContinueWaits: Story = {
  args: {
    rows: [
      held(
        "notes/theme.md",
        "warn",
        "notes/theme.md, line 12, may hold a credential, and Continue waits on it.",
      ),
    ],
  },
};

/** Every push waits on a guess, in red under a title of its own; a large file waits for an answer. */
export const EveryPushWaits: Story = {
  args: {
    rows: [
      {
        ...held(
          "notes/theme.md",
          "bad",
          "notes/theme.md, line 12, may hold a credential, and an incoming commit changes it too. Saves stay on this machine until you settle it.",
        ),
        way: {
          kind: "held-file",
          path: "notes/theme.md",
          title: "Saves not reaching the team",
        },
      },
      held(
        "exports/dump.bin",
        "warn",
        "exports/dump.bin is a new file of 11.0 MB. Ignore it or include it in Saving.",
      ),
    ],
  },
  play: async ({ canvasElement }) => {
    await expect(
      await within(canvasElement).findByText("Saves not reaching the team"),
    ).toBeVisible();
  },
};

/** After Not a secret: what it did, and Remove the entry. */
export const MarkedNotASecret: Story = {
  args: { rows: [MARKED] },
  play: async ({ canvasElement }) => {
    const remove = await within(canvasElement).findByRole("button", { name: "Remove the entry" });
    remove.focus();
    await expect(remove).toHaveFocus();
    await expectFocusInSight();
  },
};

/** An open resolve, just opened: where to finish or abort it. */
export const ResolveOpen: Story = {
  args: { rows: [resolveOpen(NOW - 120)] },
  play: async ({ canvasElement, args }) => {
    const go = await within(canvasElement).findByRole("button", { name: "Go to Saving" });
    go.focus();
    await expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await expect(args.onSaving).toHaveBeenCalledTimes(1);
  },
};

/** One left open for over a day says since when. */
export const ResolveStillOpen: Story = {
  args: { rows: [resolveOpen(NOW - 2 * 24 * 60 * 60)] },
  play: async ({ canvasElement }) => {
    await expect(await within(canvasElement).findByText("Resolve still open")).toBeVisible();
  },
};
