// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The iPhone's own Usage data page** (#10714, the prototype's variant B), drawn at an iPhone's
 * width: on, at the phone's usual text and at the largest the page follows; in a build that can't
 * send; a send's exact bytes; and the two sheets that give an ID.
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, screen, waitFor } from "storybook/test";
import {
  atAPhonesTextSize,
  expectFocusInSight,
  inAWindow,
  PHONE_BODIES,
  tabInto,
  untilFocused,
} from "../stories.testkit";
import { standing } from "../usageData.testkit";
import { usePhoneUsageData } from "./usageData";
import { untilPageOpened } from "./page.testkit";
import { aPhone, ON, type StoodIn } from "./usageData.testkit";
import { DeletedIdsOffer, UsageDataPage } from "./UsageDataPage";

function Page({ phone }: { phone: StoodIn }) {
  const usage = usePhoneUsageData(phone);
  return (
    <>
      <UsageDataPage usage={usage} back={{ to: "Settings", go: () => undefined }} />
      <DeletedIdsOffer usage={usage} />
    </>
  );
}

const meta = {
  title: "phone/UsageDataPage",
  component: Page,
  args: { phone: aPhone(ON) },
  render: ({ phone }) => <Page phone={aPhone(phone.held)} />,
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 393, blockSize: 852 }}>
        <main className="phone">
          <Story />
        </main>
      </div>
    ),
    atAPhonesTextSize(PHONE_BODIES.default),
  ],
} satisfies Meta<typeof Page>;

export default meta;
type Story = StoryObj<typeof meta>;

/** Tab reaches the answer, what can be read and Delete my data, each a finger's target. */
const reachesAll: Story["play"] = async ({ canvas }) => {
  await inAWindow(414, 873);
  await untilPageOpened("Usage data");
  await canvas.findByRole("row", { name: /^Next send/ });
  for (const one of [
    () => canvas.getByRole("radio", { name: "Send" }),
    () => canvas.getByRole("button", { name: "See exactly what's sent…" }),
    () => canvas.getByRole("button", { name: "Delete my data…" }),
  ]) {
    await tabInto(one);
    await untilFocused(one, "Tab reaches it");
    // WebKit can scroll it into sight later than the next frame in a busy run.
    await waitFor(() => expectFocusInSight());
  }
  for (const radio of canvas.getAllByRole("radio")) {
    const row = radio.closest("label") ?? radio;
    await expect(row.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
  }
  canvas.getByRole("radio", { name: "Send" }).scrollIntoView({ block: "center" });
  // The picture's frame is larger than the window, so a document left scrolled moves the page
  // inside the picture, by as much as that run happened to scroll it.
  window.scrollTo(0, 0);
};

export const On: Story = { play: reachesAll };

export const LargestText: Story = {
  decorators: [atAPhonesTextSize(PHONE_BODIES.accessibility)],
  play: reachesAll,
};

/** **No build can send yet**: it says so, and only a no is in reach. */
export const CannotSend: Story = {
  args: { phone: aPhone(standing("no_recipient")) },
  play: async ({ canvas }) => {
    await untilPageOpened("Usage data");
    await canvas.findByRole("region", { name: "This build cannot send usage data" });
    await expect(canvas.getByRole("radio", { name: "Send" })).toBeDisabled();
  },
};

/** **One send, as the bytes that left**, opened by the keyboard. */
export const OneSend: Story = {
  play: async ({ canvas, userEvent }) => {
    await untilPageOpened("Usage data");
    const row = await canvas.findByRole("row", { name: /PostHog in the EU/ });
    row.focus();
    await userEvent.keyboard("{Enter}");
    await canvas.findByRole("button", { name: "Back to Usage data" });
  },
};

/** **Off**: the last anyone sees of the IDs, until this closes. */
export const TurnedOff: Story = {
  play: async ({ canvas, userEvent }) => {
    await inAWindow(414, 873);
    await untilPageOpened("Usage data");
    await userEvent.click(await canvas.findByRole("radio", { name: "Don't send" }));
    await screen.findByRole("dialog", { name: "Usage data is off" });
  },
};

/** **Delete my data**: the IDs and where to write. Esc goes back to what opened it. */
export const DeleteMyData: Story = {
  play: async ({ canvas, userEvent }) => {
    await inAWindow(414, 873);
    await untilPageOpened("Usage data");
    await canvas.findByRole("row", { name: /^Next send/ });
    const opens = canvas.getByRole("button", { name: "Delete my data…" });
    await tabInto(() => opens);
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("dialog", { name: "Delete my data" });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await untilFocused(() => opens, "Esc goes back to what opened it");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("dialog", { name: "Delete my data" });
  },
};
