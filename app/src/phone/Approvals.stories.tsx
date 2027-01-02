// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **What a phone approves with** (ADR 0136 as amended 2026-12-26), drawn at an iPhone's width and
 * text: each reason it is reading only with its way out, an ask, a message and a new chat while it
 * is, and the one step from an old key to a new one: offered, and waiting for the press at the
 * computer. Deny and Stop stay in every one of them.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, screen, waitFor, within } from "storybook/test";
import {
  atAPhonesTextSize,
  expectFocusInSight,
  inAWindow,
  PHONE_BODIES,
  tabInto,
  untilFocused,
} from "../stories.testkit";
import type { Approval, ApprovalWays, Shown } from "./home";
import { Phone } from "./Phone";
import { ORDER_TALK, pagesOf, RUNNING, sampleHome, sampleUnlock, SHOWN, STARTS } from "./sample";
import { PhoneSettings } from "./Settings";

/** 25 January 2027, at noon. */
const LAST_DAY = Date.UTC(2027, 0, 25, 12) / 1000;
const OFFERED: Approval = { unlock: "face", step: "offered", until: LAST_DAY };
const LOCKED: Approval = { unlock: "face", reads_only: "locked" };

const WAYS: ApprovalWays = {
  changeKey: fn(() => Promise.resolve({ is: "given" as const })),
  openSettings: fn(),
  pairAgain: fn(),
};

const HOME = sampleHome({ approvals: WAYS });

/** The sample, on a phone that approves as `approval` says. */
const approving = (approval: Approval, shown: Shown = SHOWN): Shown => ({ ...shown, approval });

const settingsOf = (approval: Approval) => (
  <PhoneSettings
    computers={[
      {
        id: SHOWN.snapshot.home,
        name: "Studio Mac",
        address: "192.168.8.23",
        standing: { is: "reached" },
      },
    ]}
    onRemove={fn()}
    onAdd={fn()}
    look="phone"
    onLook={fn()}
    version="0.1.0"
    protocol="1.10"
    approval={approval}
    ways={WAYS}
  />
);

const meta = {
  title: "phone/Approvals",
  component: Phone,
  args: {
    shown: approving(LOCKED),
    home: HOME,
    unlock: sampleUnlock,
    settleMs: 0,
    settings: () => settingsOf(LOCKED),
  },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 393, blockSize: 852 }}>
        <Story />
      </div>
    ),
    atAPhonesTextSize(PHONE_BODIES.default),
  ],
} satisfies Meta<typeof Phone>;

export default meta;
type Story = StoryObj<typeof meta>;
type Keys = Parameters<NonNullable<Story["play"]>>[0]["userEvent"];

/** Goes to the way out `name` by the keyboard, which is a finger's target. */
async function reaches(name: string) {
  const way = () => screen.getByRole("button", { name });
  await tabInto(way);
  await untilFocused(way, name);
  expectFocusInSight();
  await expect(way().getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
}

/** Opens a row by the keyboard. */
async function openRow(keys: Keys, name: RegExp, heading: string) {
  const row = screen.getByRole("row", { name });
  row.focus();
  await untilFocused(() => row, `the row of ${heading}`);
  await keys.keyboard("{Enter}");
  await untilFocused(
    () => screen.getByRole("heading", { level: 2, name: heading }),
    `${heading} opens`,
  );
}

async function openSettings(keys: Keys) {
  const computer = screen.getByRole("button", { name: "Your computer and settings" });
  computer.focus();
  await keys.keyboard("{Enter}");
  await untilFocused(
    () => screen.getByRole("heading", { level: 2, name: "Settings" }),
    "Settings opens",
  );
}

/** Face ID is locked: iOS's own unlock is the way out, and the Inbox reads on. */
export const Locked: Story = {
  play: async ({ canvas }) => {
    await expect(
      canvas.getByText(/^Face ID is locked, so this phone is reading only/),
    ).toBeVisible();
    await expect(canvas.getByRole("grid", { name: "Waiting for you" })).toBeVisible();
  },
};

/** No fingerprint is set up on a phone with Touch ID, and no key is left: it pairs again after. */
export const TouchIDNotSetUp: Story = {
  args: { shown: approving({ unlock: "touch", reads_only: "not_set_up", pairs_again: true }) },
  play: async ({ canvas }) => {
    await expect(
      canvas.getByText(/Set it up in Settings, Touch ID & Passcode, then pair again\.$/),
    ).toBeVisible();
  },
};

/** No face is set up, and the phone's older key works again once one is. */
export const FaceIDNotSetUpWithAnOlderKey: Story = {
  args: { shown: approving({ unlock: "face", reads_only: "not_set_up", until: LAST_DAY }) },
  play: async ({ canvas }) => {
    await expect(canvas.getByText(/Set it up in Settings, Face ID & Passcode\.$/)).toBeVisible();
  },
};

/** The person turned Face ID off for purlis: one press opens where it is turned on. */
export const OffForPurlis: Story = {
  args: { shown: approving({ unlock: "face", reads_only: "off_for_purlis" }) },
  play: () => reaches("Open Settings"),
};

/** The phone has neither, so it answers on the computer. */
export const NoneHere: Story = {
  args: { shown: approving({ unlock: "face", reads_only: "none_here" }) },
  play: async ({ canvas }) => {
    await expect(canvas.getByText(/Answer on your computer\.$/)).toBeVisible();
  },
};

/** The enrolled face changed, which ended the key: the phone pairs again. */
export const FaceChanged: Story = {
  args: { shown: approving({ unlock: "face", reads_only: "key_gone" }) },
  play: () => reaches("Pair again"),
};

/** **An ask while the phone is reading only**: Allow is off, why is said over it, and Deny stays. */
export const AnAskReadingOnly: Story = {
  play: async ({ canvas, userEvent }) => {
    await openRow(userEvent, /^Order page/, "Order page");
    await expect(canvas.getByRole("button", { name: "Allow once" })).toBeDisabled();
    await reaches("Deny");
  },
};

/** **A message while it is**: Send is off, the words stay, and Stop stays. */
export const AMessageReadingOnly: Story = {
  args: {
    shown: approving(LOCKED, RUNNING),
    home: sampleHome({ approvals: WAYS, conversation: pagesOf(() => ORDER_TALK) }),
    start: "chats",
  },
  play: async ({ canvas, userEvent }) => {
    await openRow(userEvent, /^Order page/, "Order page");
    await canvas.findByRole("list", { name: "Messages" });
    await userEvent.click(canvas.getByRole("textbox", { name: "Message" }));
    await userEvent.keyboard("Check the totals on the receipt too");
    await expect(canvas.getByRole("button", { name: "Send" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await expect(canvas.getByRole("button", { name: "Stop…" })).toBeEnabled();
  },
};

/** **A new chat while it is**: Start chat is off, and the words stay. */
export const ANewChatReadingOnly: Story = {
  args: {
    shown: approving({ unlock: "face", reads_only: "key_gone" }, STARTS),
    start: "chats",
  },
  play: async ({ userEvent }) => {
    const start = screen.getByRole("button", { name: "New chat" });
    start.focus();
    await userEvent.keyboard("{Enter}");
    const words = await screen.findByRole("textbox", { name: "Message" });
    await userEvent.click(words);
    await userEvent.keyboard("Fix the broken links in the footer");
    await expect(screen.getByRole("button", { name: "Start chat" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await reaches("Pair again");
  },
};

/** **The step**, on the Inbox of a phone paired before approval keys, with the old key's last day. */
export const ANewKeyOffered: Story = {
  args: { shown: approving(OFFERED) },
  play: () => reaches("Continue"),
};

/** The same at an accessibility text size: nothing is cut. */
export const ANewKeyOfferedAtAnAccessibilityText: Story = {
  args: { shown: approving(OFFERED) },
  decorators: [atAPhonesTextSize(PHONE_BODIES.accessibility)],
  play: () => reaches("Continue"),
};

/** The step was cancelled at Face ID: nothing changed, and Continue asks again. */
export const ANewKeyNotMade: Story = {
  args: {
    shown: approving(OFFERED),
    home: sampleHome({
      approvals: { ...WAYS, changeKey: () => Promise.resolve({ is: "declined" }) },
    }),
  },
  play: async ({ canvas, userEvent }) => {
    await reaches("Continue");
    await userEvent.keyboard("{Enter}");
    await expect(await canvas.findByText(/so the key wasn't changed\.$/)).toBeVisible();
    await untilFocused(() => canvas.getByRole("button", { name: "Continue" }), "Continue still");
  },
};

/** The computer holds the new key and waits for the press there. */
export const WaitingForTheComputer: Story = {
  args: { shown: approving({ unlock: "face", step: "waiting", until: LAST_DAY }) },
  play: async ({ canvas }) => {
    await expect(canvas.getByText(/press Use this key\.$/)).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Continue" })).toBeNull();
  },
};

/** **Settings says what the phone approves with.** */
export const InSettings: Story = {
  args: { shown: approving({ unlock: "face" }), settings: () => settingsOf({ unlock: "face" }) },
  play: async ({ canvas, userEvent }) => {
    await openSettings(userEvent);
    await expect(canvas.getByText("This phone approves with Face ID.")).toBeVisible();
  },
};

/** The step is in Settings too. */
export const TheStepInSettings: Story = {
  args: { shown: approving(OFFERED), settings: () => settingsOf(OFFERED) },
  play: async ({ canvas, userEvent }) => {
    await openSettings(userEvent);
    const approvals = within(canvas.getByRole("region", { name: "Approvals" }));
    const go = () => approvals.getByRole("button", { name: "Continue" });
    await tabInto(go);
    await untilFocused(go, "Continue");
    expectFocusInSight();
  },
};

/** **Removing the pairing while the phone is reading only**: it can't sign that, so the question says
 *  to remove the phone on the computer too. */
export const RemovingWhileReadingOnly: Story = {
  play: async ({ userEvent }) => {
    await inAWindow(414, 873);
    await openSettings(userEvent);
    await tabInto(() => screen.getByRole("button", { name: "Remove pairing…" }));
    await userEvent.keyboard("{Enter}");
    const asked = await screen.findByRole("alertdialog");
    await waitFor(() => expect(asked).toHaveTextContent("remove this phone there too"));
    await untilFocused(
      () => within(asked).getByRole("button", { name: "Cancel" }),
      "the question opens on Cancel",
    );
  },
};
