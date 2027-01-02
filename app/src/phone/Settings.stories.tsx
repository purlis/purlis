// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone's Settings** (#10101), drawn at an iPhone's width and text: two paired computers,
 * one out of reach with what a removal came to, and the question before one. One paired computer,
 * opened from the computer button, is `Phone.stories.tsx`'s Settings.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, screen, waitFor, within } from "storybook/test";
import {
  atAPhonesTextSize,
  expectFocusInSight,
  inAWindow,
  PHONE_BODIES,
  pinnedNow,
  tabInto,
  untilFocused,
} from "../stories.testkit";
import { PhonePage } from "./Page";
import { PhoneSettings, removalSaid, type PairedComputer } from "./Settings";
import type { PhoneUsageData } from "./usageData";
import { ON } from "./usageData.testkit";

const USAGE: PhoneUsageData = {
  standing: { ...ON, sent: [] },
  deleted: [],
  answer: () => Promise.resolve(true),
  reread: () => undefined,
  forgetDeleted: () => undefined,
};

const STUDIO: PairedComputer = {
  id: "studio",
  name: "Studio Mac",
  address: "192.168.8.23",
  standing: { is: "reached" },
};
const LAPTOP: PairedComputer = {
  id: "laptop",
  name: "Work laptop",
  address: "192.168.8.40",
  standing: { is: "not_shown" },
};

const meta = {
  title: "phone/Settings",
  component: PhoneSettings,
  args: {
    computers: [STUDIO, LAPTOP],
    onRemove: fn(),
    onAdd: fn(),
    look: "phone",
    onLook: fn(),
    version: "0.1.0",
    protocol: "1.6",
  },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 393, blockSize: 852 }}>
        <main className="phone">
          <PhonePage title="Settings" back={{ to: "Inbox", go: () => {} }}>
            <Story />
          </PhonePage>
        </main>
      </div>
    ),
    atAPhonesTextSize(PHONE_BODIES.default),
  ],
} satisfies Meta<typeof PhoneSettings>;

export default meta;
type Story = StoryObj<typeof meta>;

/** **Two paired computers**: each with how it stands and its own Remove pairing, and which one's
 *  chats this version shows. The keyboard goes down them to the theme, whose list Esc closes. */
export const TwoComputers: Story = {
  play: async ({ canvas, userEvent }) => {
    await untilFocused(
      () => canvas.getByRole("heading", { level: 2, name: "Settings" }),
      "Settings opens with the keyboard on its heading",
    );
    for (const name of [
      "Remove pairing with Studio Mac…",
      "Remove pairing with Work laptop…",
      "Add a computer",
    ]) {
      await userEvent.tab();
      const one = canvas.getByRole("button", { name });
      await untilFocused(() => one, name);
      expectFocusInSight();
      await expect(one.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
    }
    await userEvent.tab();
    const theme = canvas.getByRole("button", { name: /Theme/ });
    await untilFocused(() => theme, "the theme");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("option", { name: "Purlis Classic" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("listbox")).toBeNull());
    await untilFocused(() => theme, "Esc closes the list and goes back to the theme");
  },
};

/** **This iPhone's own Usage data** is one row that says how it stands, and Enter opens its page. */
export const WithUsageData: Story = {
  args: { usage: USAGE, onUsageData: fn() },
  play: async ({ args, canvas, userEvent }) => {
    const row = canvas.getByRole("row", { name: /^Usage data, On/ });
    row.focus();
    await expect(row.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
    await userEvent.keyboard("{Enter}");
    await expect(args.onUsageData).toHaveBeenCalledOnce();
  },
};

/** The one paired computer is out of reach, and the last removal could not reach the other. */
export const OutOfReach: Story = {
  args: {
    computers: [{ ...STUDIO, standing: { is: "away", heard: Date.parse("2026-12-24T11:48:00Z") } }],
    said: removalSaid("not_reached", "Work laptop"),
  },
  decorators: [pinnedNow("2026-12-24T12:00:00Z")],
  play: async ({ canvas }) => {
    await expect(canvas.getByText("Out of reach · heard 12 min ago")).toBeVisible();
    await expect(canvas.getByText(/Remove this phone there too/)).toBeVisible();
  },
};

/** **The question before a removal**: it names the computer, says the other stays paired, and
 *  its Cancel holds the keyboard. Drawn open, in a window of the phone's size, which the
 *  question is placed in. */
export const RemoveOne: Story = {
  play: async ({ canvas, userEvent }) => {
    await inAWindow(414, 873);
    const remove = canvas.getByRole("button", { name: "Remove pairing with Work laptop…" });
    await tabInto(() => remove);
    await userEvent.keyboard("{Enter}");
    const asked = await screen.findByRole("alertdialog", {
      name: "Remove the pairing with Work laptop?",
    });
    const cancel = within(asked).getByRole("button", { name: "Cancel" });
    await untilFocused(() => cancel, "the question opens on Cancel");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await untilFocused(() => remove, "Esc removes nothing, and goes back to the button");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("alertdialog");
    await untilFocused(
      () => screen.getByRole("button", { name: "Cancel" }),
      "asked again, on Cancel",
    );
  },
};
