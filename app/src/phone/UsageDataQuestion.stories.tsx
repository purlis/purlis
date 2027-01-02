// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The iPhone's own question about Usage data** (#10713, the prototype's variant B), drawn at an
 * iPhone's width: the card in the Inbox at the phone's usual text and at the largest the page
 * follows, and what can be read from it before an answer.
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
import { PhonePage } from "./Page";
import { usePhoneUsageData } from "./usageData";
import { aPhone, type StoodIn } from "./usageData.testkit";
import { UsageDataQuestion } from "./UsageDataQuestion";

function Asked({ phone }: { phone: StoodIn }) {
  return <UsageDataQuestion usage={usePhoneUsageData(phone)} />;
}

const meta = {
  title: "phone/UsageDataQuestion",
  component: Asked,
  args: { phone: aPhone() },
  render: () => <Asked phone={aPhone()} />,
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 393, blockSize: 852 }}>
        <main className="phone">
          <PhonePage title="Inbox" large>
            <Story />
          </PhonePage>
        </main>
      </div>
    ),
  ],
} satisfies Meta<typeof Asked>;

export default meta;
type Story = StoryObj<typeof meta>;

const NAMES = ["See exactly what's sent…", "Read the privacy notice…", "Don't send", "Send"];

/** Tab goes down all four, each a finger's target, and neither answer is set apart. */
const reachesAll: NonNullable<Story["play"]> = async ({ canvas, userEvent }) => {
  await canvas.findByRole("region", { name: "May this iPhone send usage data?" });
  await tabInto(() => canvas.getByRole("button", { name: NAMES[0] }));
  for (const name of NAMES) {
    const one = canvas.getByRole("button", { name });
    await untilFocused(() => one, name);
    // WebKit can scroll it into sight later than the next frame in a busy run.
    await waitFor(() => expectFocusInSight());
    await expect(one.getBoundingClientRect().height).toBeGreaterThanOrEqual(44);
    if (name !== "Send") await userEvent.tab();
  }
  const [no, yes] = ["Don't send", "Send"].map((name) =>
    canvas.getByRole("button", { name }).getBoundingClientRect(),
  );
  await expect(Math.abs(no.width - yes.width)).toBeLessThan(1);
  await expect(Math.abs(no.height - yes.height)).toBeLessThan(1);
};

/** At the phone's usual text the two answers stand side by side. */
export const Card: Story = {
  decorators: [atAPhonesTextSize(PHONE_BODIES.default)],
  play: async (story) => {
    await reachesAll(story);
    const [no, yes] = ["Don't send", "Send"].map((name) =>
      story.canvas.getByRole("button", { name }).getBoundingClientRect(),
    );
    await expect(Math.abs(no.top - yes.top)).toBeLessThan(1);
  },
};

/** At the largest text the page follows, the answers still fit, and nothing is cut. */
export const LargestText: Story = {
  decorators: [atAPhonesTextSize(PHONE_BODIES.accessibility)],
  play: reachesAll,
};

/** **A sample's exact bytes**, in a sheet that Esc closes, back to what opened it. */
export const Sample: Story = {
  decorators: [atAPhonesTextSize(PHONE_BODIES.default)],
  play: async ({ canvas, userEvent }) => {
    await inAWindow(414, 873);
    await canvas.findByRole("region", { name: "May this iPhone send usage data?" });
    const opens = canvas.getByRole("button", { name: NAMES[0] });
    await tabInto(() => opens);
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("dialog", { name: "What usage data sends" });
    await expect(
      screen.getByRole("button", { name: /^Copy/ }).getBoundingClientRect().height,
    ).toBeGreaterThanOrEqual(44);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await untilFocused(() => opens, "Esc goes back to what opened it");
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("dialog", { name: "What usage data sends" });
  },
};
