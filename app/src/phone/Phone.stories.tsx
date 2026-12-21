// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone layout** (#9763), drawn on sample data at a phone's width and text: the Inbox, an
 * ask and its answers, a chat's report, what its branch changed and its screen, and the two side
 * by side where there is room. Each is walked by the keyboard, held to axe and compared with its
 * baseline in Chromium and WebKit (`docs/component-stories.md`).
 */
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, screen, waitFor, within } from "storybook/test";
import { atAPhonesText, expectFocusInSight, inAWindow, untilFocused } from "../stories.testkit";
import type { Home, KeptAnswer, Shown, Unlock } from "./home";
import { Phone } from "./Phone";
import { INSTALL, NOT_WHOLE, NOW, PUSH, sampleHome, sampleUnlock, SHOWN, withAsks } from "./sample";

const never = () => new Promise<never>(() => {});

const meta = {
  title: "phone/Phone",
  component: Phone,
  args: { shown: SHOWN, home: sampleHome(), unlock: sampleUnlock, settleMs: 0 },
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 360, blockSize: 640 }}>
        <Story />
      </div>
    ),
    atAPhonesText,
  ],
} satisfies Meta<typeof Phone>;

export default meta;
type Story = StoryObj<typeof meta>;
type Keys = Parameters<NonNullable<Story["play"]>>[0]["userEvent"];

/** Everything a finger presses, as it is drawn now, is at least 44 px each way. */
async function expectFingersTargets() {
  for (const one of document.querySelectorAll<HTMLElement>('.phone [role="row"], .phone button')) {
    const box = one.getBoundingClientRect();
    if (box.width === 0) continue;
    await expect(Math.min(box.height, box.width)).toBeGreaterThanOrEqual(44);
  }
}

/** Opens `name` from the list of chats by the keyboard, and waits for its heading to have it. */
async function openRow(keys: Keys, list: string, name: RegExp, heading: string) {
  const row = within(screen.getByRole("grid", { name: list })).getByRole("row", { name });
  row.focus();
  await untilFocused(() => row, `the row of ${heading}`);
  await keys.keyboard("{Enter}");
  await untilFocused(
    () => screen.getByRole("heading", { level: 2, name: heading }),
    `${heading} opens with the keyboard on its heading`,
  );
}

const openInstall = (keys: Keys) => openRow(keys, "Waiting for you", /^Order page/, "Order page");
const openFooter = (keys: Keys) => openRow(keys, "Chats", /^Footer links/, "Footer links");

/** **What waits is first**, with its count; Enter opens an ask, and Back comes back to its row. */
export const Inbox: Story = {
  play: async ({ canvas, userEvent }) => {
    await expectFingersTargets();
    const waiting = within(canvas.getByRole("grid", { name: "Waiting for you" }));
    const [first, second] = waiting.getAllByRole("row");
    await userEvent.tab();
    await untilFocused(() => first, "Tab lands on what waits first");
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(() => second, "Down moves to the next ask");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await untilFocused(
      () => canvas.getByRole("heading", { level: 2, name: "Opening hours › Release" }),
      "the ask opens with the keyboard on its heading",
    );
    await userEvent.tab({ shift: true });
    const back = canvas.getByRole("button", { name: "Back to Inbox" });
    await untilFocused(() => back, "Back is before the heading");
    await userEvent.keyboard("{Enter}");
    await untilFocused(
      () => canvas.getByRole("row", { name: /^Opening hours › Release/ }),
      "Back returns to the row that was opened",
    );
  },
};

/** Nothing waits, Quiet is on and the person is away, as the home reports them. */
export const NothingWaits: Story = {
  args: {
    shown: {
      reached: true,
      snapshot: {
        ...withAsks([]).snapshot,
        finished: [],
        marks: { quiet: { until: NOW + 5_400 }, away: { since: NOW - 3_600 } },
      },
    },
  },
  play: async ({ canvas, userEvent }) => {
    await expect(canvas.getByText("Nothing waits for you")).toBeVisible();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("row", { name: /^Order page/ }),
      "Tab lands on the first chat",
    );
    expectFocusInSight();
  },
};

/** The computer can't be reached: what it last sent is still read, and only a Deny is offered,
 *  to be sent when it can be (#9765). */
export const NotReached: Story = {
  args: { shown: { ...withAsks([INSTALL]), reached: false } satisfies Shown },
  play: async ({ canvas, userEvent }) => {
    await expect(canvas.getByText(/can't be reached\. This is what it last sent/)).toBeVisible();
    await openInstall(userEvent);
    await expect(canvas.getByText(/To allow this, wait until it can be reached/)).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Allow once" })).toBeNull();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Deny" }), "Deny");
    expectFocusInSight();
  },
};

const SENT_LATER: KeptAnswer[] = [
  {
    action: "01JKEPT0000000000000000001",
    project: INSTALL.project,
    chat: INSTALL.chat,
    ask: INSTALL.ask,
    digest: INSTALL.digest,
    label: "Deny",
    says: "Run this command in the shop folder: npm install --save-exact @shop/receipts@2.4.1",
  },
  {
    action: "01JKEPT0000000000000000002",
    project: INSTALL.project,
    chat: 7,
    ask: "01JB2Z3V5K7M9P1R3T5W7Y9A99",
    digest: "c1",
    label: "Deny",
    says: "Run this command in the shop folder: rm -rf build",
    acted: { class: "nothing_done", outcome: { answered_elsewhere: { by: "local-ui" } } },
  },
];

/** **Answers sent later** (#9765): a Deny waiting for the computer, on its ask and in the Inbox,
 *  and one that arrived after the ask was answered on the computer. */
export const AnswersSentLater: Story = {
  args: {
    shown: { ...withAsks([INSTALL]), reached: false, answers: SENT_LATER } satisfies Shown,
  },
  play: async ({ canvas, userEvent }) => {
    const kept = within(canvas.getByRole("region", { name: "Answers sent later" }));
    await expect(kept.getByText(/Your answer, Deny, will be sent when/)).toBeVisible();
    await expect(
      kept.getByText("This was already answered on your computer. Your answer did nothing."),
    ).toBeInTheDocument();
    await openInstall(userEvent);
    const answer = within(canvas.getByRole("group", { name: "Your answer" }));
    await expect(answer.getByText(/Your answer, Deny, will be sent when/)).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Deny" })).toBeNull();
    expectFocusInSight();
  },
};

/** An ask shown whole: Allow once asks the phone for its unlock, then says what came of it. */
export const AnAsk: Story = {
  args: { home: sampleHome({ act: fn(sampleHome().act) }) },
  play: async ({ canvas, userEvent, args }) => {
    await openInstall(userEvent);
    await expectFingersTargets();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Allow once" }), "Allow once");
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Deny" }), "Deny");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByText("Answered: Deny.")).toBeVisible());
    await expect(args.home.act).toHaveBeenCalledTimes(1);
  },
};

/** A high-risk ask says so, and why, under its words. */
export const AHighRiskAsk: Story = {
  args: { shown: withAsks([PUSH]) },
  play: async ({ canvas, userEvent }) => {
    await openRow(userEvent, "Waiting for you", /High risk$/, "Opening hours › Release");
    await expect(canvas.getByText("High risk", { selector: ".phone-ask *" })).toBeVisible();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Allow once" }), "Allow once");
    expectFocusInSight();
  },
};

/** An ask that can't be shown whole offers no Allow, and says where to read it. */
export const AnAskNotShownWhole: Story = {
  args: { shown: withAsks([NOT_WHOLE]) },
  play: async ({ canvas, userEvent }) => {
    await openRow(userEvent, "Waiting for you", /^Price import/, "Price import");
    await expect(canvas.getByText(/Open it on your computer to read it whole/)).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Allow once" })).toBeNull();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Deny" }), "Deny alone");
    expectFocusInSight();
  },
};

/** The phone is asking for its unlock: Cancel goes back to the answers with nothing sent. */
export const Unlocking: Story = {
  args: { unlock: never satisfies Unlock },
  play: async ({ canvas, userEvent }) => {
    await openInstall(userEvent);
    const allow = () => canvas.getByRole("button", { name: "Allow once" });
    await userEvent.tab();
    await untilFocused(allow, "Allow once");
    await userEvent.keyboard("{Enter}");
    const cancel = await canvas.findByRole("button", { name: "Cancel" });
    await expectFingersTargets();
    await userEvent.tab();
    await untilFocused(() => cancel, "Cancel is the next stop");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(allow()).toBeVisible());
    await userEvent.tab();
    await untilFocused(allow, "Allow once again");
    await userEvent.keyboard("{Enter}");
    await canvas.findByRole("button", { name: "Cancel" });
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Cancel" }), "Cancel again");
    expectFocusInSight();
  },
};

/** The phone was not unlocked: nothing was sent, and Try again asks once more. */
export const NotUnlocked: Story = {
  args: { unlock: () => Promise.resolve({ is: "declined" }) },
  play: async ({ canvas, userEvent }) => {
    await openInstall(userEvent);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByText(/so nothing was sent/)).toBeVisible());
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Try again" }), "Try again");
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Cancel" }), "then Cancel");
    expectFocusInSight();
  },
};

/** A chat's report, and the ways to what it changed and its screen. */
export const AReport: Story = {
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await waitFor(() => expect(canvas.getByText("All 14 tests pass.")).toBeVisible());
    await expectFingersTargets();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "See what changed" }), "changes");
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "See its screen" }), "screen");
    expectFocusInSight();
  },
};

/**
 * **The list of changed files, once its rows are drawn** (#10151). A grid is committed before
 * React Aria hands it its rows (they arrive with its store's subscription, a task later), and a
 * Tab in between lands on a grid with no row to pass the keyboard to, where it stays.
 */
async function changedFiles(canvas: ReturnType<typeof within>) {
  const files = within(await canvas.findByRole("grid", { name: "Changed files" }));
  await files.findAllByRole("row");
  return files;
}

/** The files a branch changed. */
export const ChangedFiles: Story = {
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const files = await changedFiles(canvas);
    await expectFingersTargets();
    await userEvent.tab();
    await untilFocused(() => files.getAllByRole("row")[0], "Tab lands on the first file");
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(() => files.getAllByRole("row")[1], "Down moves to the next file");
    expectFocusInSight();
  },
};

/** One file's change, in one column, its long lines broken. */
export const AFilesChange: Story = {
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const files = await changedFiles(canvas);
    await userEvent.tab();
    await untilFocused(() => files.getAllByRole("row")[0], "the first file");
    await userEvent.keyboard("{Enter}");
    const drawn = () => canvas.getByRole("textbox", { name: "site/footer.html, what changed" });
    await waitFor(() => expect(drawn()).toBeVisible(), { timeout: 10_000 });
    // What was there is drawn over what replaced it, and nothing scrolls sideways.
    const change = canvas.getByRole("group", { name: "What changed in site/footer.html" });
    await expect(change).toHaveTextContent("/contact-us");
    const scroller = drawn().closest(".cm-scroller");
    if (scroller === null) throw new Error("the change is drawn in no scroller");
    await expect(scroller.scrollWidth).toBeLessThanOrEqual(scroller.clientWidth);
    await userEvent.tab();
    await untilFocused(drawn, "Tab reaches the change");
  },
};

/** A chat's screen, its secrets masked by the home. */
export const AScreen: Story = {
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await userEvent.tab();
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const region = await canvas.findByRole("region", { name: "The screen of Footer links" });
    await waitFor(() => expect(region).toHaveTextContent("‹secret: SITE_KEY›"));
    await userEvent.tab();
    await untilFocused(() => region, "Tab reaches the screen");
    expectFocusInSight();
  },
};

/** A screen holding a value that can't be masked is not shown, and says where to read it. */
export const AScreenNotMasked: Story = {
  args: {
    home: sampleHome({
      screen: (() => Promise.resolve({ masked: false })) satisfies Home["screen"],
    }),
  },
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await userEvent.tab();
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(canvas.getByText("The screen can't be shown on a phone")).toBeVisible(),
    );
    await userEvent.tab({ shift: true });
    await untilFocused(
      () => canvas.getByRole("button", { name: "Back to Footer links" }),
      "Back goes to the chat",
    );
    expectFocusInSight();
  },
};

/** **Where there is room, both stand side by side** and Back to the Inbox is not drawn. */
export const OnAWideScreen: Story = {
  decorators: [
    (Story) => (
      <div style={{ inlineSize: 900, blockSize: 640 }}>
        <Story />
      </div>
    ),
  ],
  play: async ({ canvas, userEvent }) => {
    await inAWindow(960, 720);
    await expect(canvas.getByText("Nothing is open")).toBeVisible();
    await openInstall(userEvent);
    await expect(canvas.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Back to Inbox" })).toBeNull();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Allow once" }), "Allow once");
    expectFocusInSight();
  },
};
