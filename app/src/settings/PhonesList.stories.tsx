// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The list of paired phones** (ADR 0136 as amended 2026-12-26): what each approves with, a new
 * key that waits for a press, and a press that came after the phone made another key. The core is
 * faked at its command boundary.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { expect, userEvent, within } from "storybook/test";
import type { PhoneShown } from "../bindings";
import { expectFocusInSight, pictureNow, untilFocused } from "../stories.testkit";
import { pairedPhones } from "./phones";

const day = (month: number, date: number, hour = 12, minute = 0) =>
  Math.floor(new Date(2026, month - 1, date, hour, minute).getTime() / 1000);

const phone = (device: string, name: string, more: Partial<PhoneShown>): PhoneShown => ({
  device,
  name,
  paired_at: 5,
  last_seen: null,
  linked: true,
  approves: { with: "face_id", until: null },
  waiting_key: null,
  ...more,
});

/** The hash that names a phone's new key, as long as the host gives it. */
const hash = (start: string) => start.padEnd(64, "0");

const OLD = { with: "old_key" as const, until: day(1, 25) };
const SAMS = phone("1", "Sam's iPhone", {
  approves: OLD,
  waiting_key: { key: hash("3f9a12bc45de"), with: "face_id", given_at: day(1, 4, 14, 5) },
});

let phones: PhoneShown[] = [];
/** The phones once a press was refused, where it is. */
let later: PhoneShown[] | undefined;
let sent: unknown[] = [];

/** The row's control, on a page of Settings at the width it has in the window. */
function PairedPhones() {
  const { control } = pairedPhones.useControl();
  return (
    <div className="ui-settings-page" style={{ inlineSize: "min(40rem, 100vw - 3rem)" }}>
      <h2 id="paired-phones">Paired phones</h2>
      {typeof control === "function"
        ? control({ id: "phones", labelledBy: "paired-phones" } as never)
        : control}
    </div>
  );
}

const meta = {
  component: PairedPhones,
  parameters: { screenshot: "page" },
  beforeEach: () => {
    later = undefined;
    sent = [];
    mockIPC((cmd, args) => {
      if (cmd === "phones_shown")
        return { phones: structuredClone(phones), route: null, pairing: null };
      if (cmd === "settle_phone_key") {
        sent.push(args);
        if (later !== undefined) {
          phones = later;
          throw "this phone's new key changed";
        }
      }
      return null;
    });
    return () => clearMocks();
  },
} satisfies Meta<typeof PairedPhones>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Every way a phone may approve, and a new key: Tab reaches both buttons, then Remove. */
export const NewKeyWaits: Story = {
  beforeEach: () => {
    phones = [
      SAMS,
      phone("2", "Mia's iPhone", {}),
      phone("3", "iPhone SE", { approves: { with: "touch_id", until: null }, linked: false }),
      phone("4", "Old phone", { approves: { with: "nothing", until: null }, linked: false }),
    ];
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const use = await canvas.findByRole("button", { name: "Use this key for Sam's iPhone" });
    await userEvent.tab();
    await untilFocused(() => use, "Use this key");
    expectFocusInSight();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Don't use it for Sam's iPhone" }),
      "Don't use it",
    );
    expectFocusInSight();
    await expect(sent).toEqual([]);
    await pictureNow();
  },
};

/** The phone made another key before the press: the row says so, and nothing was used. */
export const KeyChanged: Story = {
  beforeEach: () => {
    phones = [SAMS];
    const key = hash("b81c07e6d2f4");
    later = [{ ...SAMS, waiting_key: { key, with: "face_id", given_at: day(1, 4, 14, 20) } }];
  },
  play: async ({ canvasElement }) => {
    const canvas = within(canvasElement);
    const use = await canvas.findByRole("button", { name: "Use this key for Sam's iPhone" });
    await userEvent.tab();
    await untilFocused(() => use, "Use this key");
    await userEvent.keyboard("{Enter}");
    await expect(await canvas.findByRole("alert")).toHaveTextContent("Check your iPhone");
    await expect(sent).toHaveLength(1);
    expectFocusInSight();
    await pictureNow();
  },
};
