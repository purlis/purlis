// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **A chat's conversation on a phone** (#9917, #10104), at an iPhone's width and text: one entry
 * of each kind with the composer under them, a long one read a page at a time, and what it says
 * while it is read, empty, not shown, not answered and out of reach; and the Inbox's rows of
 * finished chats, which say what each said last. Each is walked by the keyboard, held to axe and
 * compared with its baseline in Chromium and WebKit (`docs/component-stories.md`).
 */
import { useState } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, screen, waitFor, within } from "storybook/test";
import {
  atAPhonesTextSize,
  expectFocusInSight,
  expectReadableAtTwiceTheText,
  PHONE_BODIES,
  untilFocused,
} from "../stories.testkit";
import { expectNativeBars } from "./bars.testkit";
import type { Home, Shown } from "./home";
import { untilPageOpened } from "./page.testkit";
import { Phone } from "./Phone";
import {
  FOOTER,
  FOOTER_TALK,
  longTalk,
  NOW,
  ORDER_PAGE,
  pagesOf,
  PRICE_IMPORT,
  RUNNING,
  sampleHome,
  sampleUnlock,
  SHOWN,
} from "./sample";

const never = () => new Promise<never>(() => {});

const meta = {
  title: "phone/Conversation",
  component: Phone,
  args: {
    shown: RUNNING,
    home: sampleHome(),
    unlock: sampleUnlock,
    settleMs: 0,
    start: "chats",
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

const talks = (conversation: Home["conversation"]) => sampleHome({ conversation });

/** Everything a finger presses, as it is drawn now, is at least 44 px each way. */
async function expectFingersTargets() {
  const pressed = '.phone [role="row"], .phone button, .phone [role="tab"]';
  for (const one of document.querySelectorAll<HTMLElement>(pressed)) {
    const box = one.getBoundingClientRect();
    if (box.width === 0) continue;
    // A control drawn smaller than a finger takes a press over the room its `::after` covers.
    const past = getComputedStyle(one, "::after");
    const height = Math.max(box.height, parseFloat(past.blockSize) || 0);
    const width = Math.max(box.width, parseFloat(past.inlineSize) || 0);
    await expect(Math.min(height, width)).toBeGreaterThanOrEqual(44);
  }
}

/** Opens Order page from the list of chats, and goes past the line for its tasks to its tabs. */
async function openOrderPage(keys: Keys) {
  const row = screen.getByRole("row", { name: /^Order page/ });
  row.focus();
  await untilFocused(() => row, "the chat's row");
  await keys.keyboard("{Enter}");
  await untilPageOpened("Order page");
  await keys.tab();
  await untilFocused(
    () => screen.getByRole("button", { name: /^1 task\b/ }),
    "then the line for its tasks",
  );
  await keys.tab();
  await untilFocused(() => screen.getByRole("tab", { name: "Conversation" }), "then its tabs");
}

/** What stands around a chat's conversation, over and under it. */
const CHAT_BARS = ["navigation bar", "chat tabs", "status line", "composer"] as const;

const messages = () => screen.findByRole("list", { name: "Messages" });

/** What scrolls the conversation. */
const scroller = () => screen.getByRole("tabpanel", { name: "Conversation" });
const fromBottom = () => {
  const { scrollHeight, scrollTop, clientHeight } = scroller();
  return scrollHeight - scrollTop - clientHeight;
};

/**
 * **A running chat**: what you and purlis sent, what it ran and answered, its tasks, an ask
 * answered and one that waits, and an entry not shown. It opens at its newest, over the composer,
 * whose line says what the chat does and offers Stop.
 */
export const Running: Story = {
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    const all = within(await messages()).getAllByRole("listitem");
    await expect(all).toHaveLength(11);
    await expect(all[10]).toHaveTextContent(/waits for the chat$/);
    await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
    await expectFingersTargets();
    expectNativeBars(CHAT_BARS);
    const box = canvas.getByRole("textbox", { name: "Message" });
    box.focus();
    await untilFocused(() => box, "the composer");
    await expect(canvas.getByRole("button", { name: "Send" })).toHaveAttribute(
      "aria-disabled",
      "true",
    );
    await userEvent.tab({ shift: true });
    const stop = canvas.getByRole("button", { name: "Stop…" });
    await untilFocused(() => stop, "Stop is over it");
    expectFocusInSight();
    // Its ring is whole: the box under it covers none of what Stop reaches over (#10128).
    const { left, width, bottom } = stop.getBoundingClientRect();
    await expect(document.elementFromPoint(left + width / 2, bottom - 1)).toBe(stop);
  },
};

/** The same conversation from its start: what the chat is, then what you asked first. */
export const FromItsStart: Story = {
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    await messages();
    await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
    // Until the page has heard it leave the end, what is drawn late takes it back there.
    let stood = 0;
    await waitFor(async () => {
      stood = scroller().scrollTop === 0 ? stood + 1 : 0;
      scroller().scrollTo({ top: 0 });
      await new Promise(requestAnimationFrame);
      if (stood < 3) throw new Error("still leaving the end");
    });
    await expect(canvas.getByText("Chat · steward · Claude Code · started 1 task")).toBeVisible();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("row", { name: /^Task: Payment tests/ }),
      "Tab reaches the task it started",
    );
    expectFocusInSight();
  },
};

/** Words being written: the composer grows with its lines, and Send is on. */
export const Writing: Story = {
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    await messages();
    const box = canvas.getByRole("textbox", { name: "Message" });
    box.focus();
    await untilFocused(() => box, "the composer");
    const rest = box.getBoundingClientRect().height;
    await userEvent.keyboard("Show the receipt number next to the link, and the total under it.");
    await waitFor(() => expect(box.getBoundingClientRect().height).toBeGreaterThan(rest));
    // The newest message stays in sight over the taller composer.
    await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Send" }), "then Send");
    await expectFingersTargets();
    expectFocusInSight();
  },
};

/** **A long conversation** opens at its newest; Show earlier messages reads the page before it,
 *  and what was being read stays where it was. */
export const Long: Story = {
  args: { home: talks(pagesOf(() => longTalk(40))) },
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    const drawn = async () => within(await messages()).getAllByRole("listitem");
    await expect(await drawn()).toHaveLength(50);
    await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
    await userEvent.tab();
    const earlier = () => canvas.getByRole("button", { name: "Show earlier messages" });
    await untilFocused(earlier, "Tab reaches the way to older messages");
    const below = fromBottom();
    await userEvent.keyboard("{Enter}");
    await waitFor(async () => expect(await drawn()).toHaveLength(100));
    await waitFor(() => expect(Math.abs(fromBottom() - below)).toBeLessThanOrEqual(2));
    // The keyboard stays on it, and Tab from it brings what it reaches into sight.
    await expect(earlier()).toHaveFocus();
    earlier().scrollIntoView({ block: "nearest" });
    expectFocusInSight();
  },
};

/** Answers the read behind a chat opened again, in the two stories below. */
let answerNow: () => void = () => undefined;

/** A phone whose first read of Order page is answered with 40 turns, and the next only by
 *  {@link answerNow}, with two turns more: so its newest page begins six entries later. */
function ReadOnce(args: Parameters<typeof Phone>[0]) {
  const [home] = useState(() => {
    let reads = 0;
    return talks((chat, page) => {
      if (chat !== ORDER_PAGE) return never();
      reads += 1;
      if (reads === 1) return pagesOf(() => longTalk(40))(chat, page);
      return new Promise((resolve) => {
        answerNow = () => resolve(pagesOf(() => longTalk(42))(chat, page));
      });
    });
  });
  return <Phone {...args} home={home} />;
}

/** Order page, read to its newest message, left, and opened again: drawn at once. */
async function openAgain(keys: Keys) {
  await openOrderPage(keys);
  await messages();
  await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
  await keys.click(screen.getByRole("button", { name: "Back to Chats" }));
  await waitFor(() => expect(screen.queryByRole("list", { name: "Messages" })).toBeNull());
  await openOrderPage(keys);
  await expect(
    within(screen.getByRole("list", { name: "Messages" })).getAllByRole("listitem"),
  ).toHaveLength(50);
}

/** **A chat opened again** (#10350) is drawn at once, at its newest, as the computer last sent it.
 *  Where the computer takes a while to say what is new, a line under it says so. */
export const OpenedAgain: Story = {
  render: (args) => <ReadOnce {...args} />,
  play: async ({ canvas, userEvent }) => {
    await openAgain(userEvent);
    await waitFor(() => expect(canvas.getByText("Reading newer messages…")).toBeVisible(), {
      timeout: 3_000,
    });
    await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
    expectFocusInSight();
  },
};

/** What was being read further up stays where it was when the newest page takes the place of the
 *  one kept, which began earlier and ended earlier. */
export const PutRightWhileReading: Story = {
  render: (args) => <ReadOnce {...args} />,
  play: async ({ canvas, userEvent }) => {
    await openAgain(userEvent);
    await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
    const read = () => canvas.getByText("Page 33 is right, and its tests pass.");
    read().scrollIntoView({ block: "center" });
    await waitFor(() => expect(fromBottom()).toBeGreaterThan(100));
    await waitFor(() => expect(canvas.getByText("Reading newer messages…")).toBeInTheDocument(), {
      timeout: 3_000,
    });
    const { top } = read().getBoundingClientRect();
    answerNow();
    await canvas.findByText("Page 42 is right, and its tests pass.");
    await expect(Math.abs(read().getBoundingClientRect().top - top)).toBeLessThanOrEqual(2);
    expectFocusInSight();
  },
};

/** The conversation being read. */
export const BeingRead: Story = {
  args: { home: talks(never) },
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    await expect(canvas.getByText("Reading the conversation")).toBeVisible();
    expectFocusInSight();
  },
};

/** A chat that has said and done nothing yet. */
export const Empty: Story = {
  args: { home: talks(pagesOf(() => [])) },
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    await waitFor(() => expect(canvas.getByText("Nothing to show yet")).toBeVisible());
    expectFocusInSight();
  },
};

/** A conversation the computer does not send says where to read it. */
export const OnTheComputerAlone: Story = {
  args: { home: talks(() => Promise.resolve({ masked: false })) },
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    await waitFor(() =>
      expect(canvas.getByText("The conversation can't be shown on a phone")).toBeVisible(),
    );
    await expect(canvas.getByText("Open the chat on your computer to read it.")).toBeVisible();
    expectFocusInSight();
  },
};

/** The computer did not answer: Try again reads once more. */
export const NotAnswered: Story = {
  args: { home: talks(() => Promise.reject(new Error("lost"))) },
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    const again = () => canvas.getByRole("button", { name: "Try again" });
    await waitFor(() => expect(again()).toBeVisible());
    await expect(canvas.getByText("The conversation couldn't be read")).toBeVisible();
    await userEvent.tab();
    await untilFocused(again, "Try again");
    await expectFingersTargets();
    expectFocusInSight();
  },
};

/** The chat has ended, and the computer reads it no more: it says so, and offers no Try again. */
export const Ended: Story = {
  args: {
    home: talks(() => Promise.reject(new Error("gone"))),
    shown: {
      ...RUNNING,
      snapshot: {
        ...RUNNING.snapshot,
        chats: RUNNING.snapshot.chats.map((one) =>
          one.chat === ORDER_PAGE ? { ...one, state: "ended", chat_state: "ended" } : one,
        ),
      },
    } satisfies Shown,
  },
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    await waitFor(() => expect(canvas.getByText("This chat has ended")).toBeVisible());
    await expect(canvas.queryByRole("button", { name: "Try again" })).toBeNull();
    expectFocusInSight();
  },
};

/** The computer went out of reach: what was read stays, and the composer says when it is back. */
export const OutOfReach: Story = {
  args: { shown: { ...RUNNING, reached: false } satisfies Shown },
  play: async ({ canvas, userEvent }) => {
    await openOrderPage(userEvent);
    await messages();
    await expect(canvas.getByText(/This is the chat as it last was/)).toBeVisible();
    await expect(canvas.getByText(/when your computer is back in reach/)).toBeVisible();
    await expect(canvas.queryByRole("textbox", { name: "Message" })).toBeNull();
    await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
    expectFocusInSight();
  },
};

/** The conversation at one of the larger text sizes: nothing scrolls sideways, but the row of tabs
 *  where they are wider than the phone (`PageTabs`). */
const atTheSize = (body: number, tabsFit = true): Story => ({
  decorators: [atAPhonesTextSize(body)],
  play: async ({ userEvent }) => {
    await openOrderPage(userEvent);
    const all = within(await messages()).getAllByRole("listitem");
    await waitFor(() => expect(fromBottom()).toBeLessThanOrEqual(1));
    await expectFingersTargets();
    expectNativeBars(CHAT_BARS, { isLarger: true });
    if (tabsFit) expectReadableAtTwiceTheText(all);
    await expect(scroller().scrollWidth).toBe(scroller().clientWidth);
    expectFocusInSight();
  },
});

/** The conversation at the larger text sizes: body 21. */
export const AtALargerText = atTheSize(PHONE_BODIES.larger);

/** The conversation at the accessibility text sizes: body 28. */
export const AtAnAccessibilityText = atTheSize(PHONE_BODIES.accessibility, false);

/** What each finished chat's read answers, by its chat. */
const FINISHED: Readonly<Record<string, Home["conversation"]>> = {
  [FOOTER]: pagesOf(() => FOOTER_TALK),
  [ORDER_PAGE]: () => Promise.resolve({ masked: false }),
  [PRICE_IMPORT]: never,
};

/**
 * **The Inbox's finished chats** say the first lines of what each said last, two at most: one
 * read, one the computer keeps to itself, and one still being read.
 */
export const FinishedInTheInbox: Story = {
  args: {
    start: "inbox",
    home: talks((chat, page) => (FINISHED[chat] ?? never)(chat, page)),
    shown: {
      ...SHOWN,
      snapshot: {
        ...SHOWN.snapshot,
        asks: [],
        finished: [
          { chat: FOOTER, at: NOW - 7_300 },
          { chat: ORDER_PAGE, at: NOW - 8_000 },
          { chat: PRICE_IMPORT, at: NOW - 9_000 },
        ],
      },
    },
  },
  play: async ({ canvas, userEvent }) => {
    const rows = () => within(canvas.getByRole("grid", { name: "Finished" })).getAllByRole("row");
    await expect(rows()).toHaveLength(3);
    await waitFor(() => expect(rows()[0]).toHaveTextContent(/The footer links are fixed\./));
    await waitFor(() =>
      expect(rows()[1]).toHaveTextContent("Open the chat on your computer to read what it said."),
    );
    await expect(rows()[2]).toHaveTextContent("Reading what it said…");
    await userEvent.tab();
    await untilFocused(() => rows()[0], "Tab lands on the first");
    await expectFingersTargets();
    expectFocusInSight();
  },
};
