// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/**
 * **The phone layout** (#9763, #10099), drawn on sample data at an iPhone's width and text: its
 * two tabs and the tab bar, an ask marked seen or snoozed (#10102, #10455), the chats grouped, searched and as the window sends them today
 * (#9916), the large title giving way, Settings, an ask and its answers, a
 * chat's tabs of what its branch changed and its screen (its conversation is
 * `Conversation.stories.tsx`'s), swiping back, the three text sizes, and
 * a tab beside what it opened where there is room. Each is walked by the keyboard, held to axe
 * and compared with its baseline in Chromium and WebKit (`docs/component-stories.md`).
 */
import { useState, type ComponentProps } from "react";
import type { Meta, StoryObj } from "@storybook/react-vite";
import { expect, fn, screen, spyOn, waitFor, within } from "storybook/test";
import {
  atAPhonesTextSize,
  expectFocusInSight,
  expectReadableAtTwiceTheText,
  inAWindow,
  pictureNow,
  pinnedNow,
  PHONE_BODIES,
  untilFocused,
  untilSettled,
} from "../stories.testkit";
import { expectNativeBars } from "./bars.testkit";
import type { Home, KeptAnswer, Shown, Unlock } from "./home";
import { LISTED_WITHIN } from "./NewChat";
import { untilPageOpened } from "./page.testkit";
import { Phone } from "./Phone";
import {
  GROUPED,
  GROUPED_TODAY,
  INSTALL,
  NESTED,
  NOT_WHOLE,
  NOW,
  PUSH,
  sampleHome,
  sampleUnlock,
  SHOWN,
  STARTS,
  TROUBLED,
  withAsks,
} from "./sample";
import { PhoneSettings } from "./Settings";

const never = () => new Promise<never>(() => {});

/** What Settings holds (#10101): one paired computer, as the live page hands it. */
const SETTINGS = (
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
    protocol="1.6"
  />
);

/** An iPhone 16's screen, in points. */
const IPHONE = { inlineSize: 393, blockSize: 852 } as const;

const meta = {
  title: "phone/Phone",
  component: Phone,
  args: {
    shown: SHOWN,
    home: sampleHome(),
    unlock: sampleUnlock,
    settleMs: 0,
    settings: () => SETTINGS,
  },
  decorators: [
    (Story) => (
      <div style={IPHONE}>
        <Story />
      </div>
    ),
    atAPhonesTextSize(PHONE_BODIES.default),
  ],
} satisfies Meta<typeof Phone>;

export default meta;
type Story = StoryObj<typeof meta>;
type Keys = Parameters<NonNullable<Story["play"]>>[0]["userEvent"];

/** Everything a finger presses, as it is drawn now, is at least 44 px each way. */
async function expectFingersTargets() {
  const pressed = '.phone [role="row"], .phone button, .phone [role="link"]';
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

/** Goes to the Chats tab from the tab bar, and waits for its large title. */
async function toChats(keys: Keys) {
  await keys.click(screen.getByRole("link", { name: "Chats" }));
  await waitFor(() =>
    expect(screen.getByRole("heading", { level: 1, name: "Chats" })).toBeVisible(),
  );
}

/** Back's words are whole: nothing cuts them, and the title starts after them (#10128). */
async function expectBackWhole(back: HTMLElement) {
  const words = back.querySelector('[data-part="label"]');
  const title = back.closest(".phone-head")?.querySelector<HTMLElement>(".phone-title");
  if (!words || !title) throw new Error("Back has no words, or its bar no title");
  // By layout, which the slide in moves nothing of: WebKit moves a box it is asked for twice.
  for (const one of [words, back])
    await expect(one.scrollWidth).toBeLessThanOrEqual(one.clientWidth + 1);
  await expect(back.offsetParent).toBe(title.offsetParent);
  await expect(back.offsetLeft + back.offsetWidth).toBeLessThanOrEqual(title.offsetLeft + 1);
}

/** Opens `name` from the list of chats by the keyboard, and waits for its heading to have it. */
async function openRow(keys: Keys, list: string, name: RegExp, heading: string) {
  const row = within(screen.getByRole("grid", { name: list })).getByRole("row", { name });
  row.focus();
  await untilFocused(() => row, `the row of ${heading}`);
  await keys.keyboard("{Enter}");
  await untilPageOpened(heading);
}

const openInstall = (keys: Keys) => openRow(keys, "Waiting for you", /^Order page/, "Order page");
const openFooter = async (keys: Keys) => {
  await toChats(keys);
  await openRow(keys, "Chats", /^Footer links/, "Footer links");
};

/**
 * **What waits is first**, counted over its list and on the tab bar's Inbox; Enter opens an ask,
 * which takes the whole height with no tab bar, and Back comes back to its row.
 */
export const Inbox: Story = {
  play: async ({ canvas, userEvent }) => {
    await expectFingersTargets();
    const inbox = canvas.getByRole("link", { name: "Inbox" });
    await expect(inbox).toHaveAttribute("aria-current", "page");
    await expect(inbox).toHaveAccessibleDescription("3 asks wait for you");
    const waiting = within(canvas.getByRole("grid", { name: "Waiting for you" }));
    const [first, second] = waiting.getAllByRole("row");
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Your computer and settings" }),
      "Tab lands on the computer button at the bar's end",
    );
    await userEvent.tab();
    await untilFocused(() => first, "then on what waits first");
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(() => second, "Down moves to the next ask");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await untilPageOpened("Opening hours › Release");
    await expect(canvas.queryByRole("navigation", { name: "Places" })).toBeNull();
    await userEvent.tab({ shift: true });
    const back = canvas.getByRole("button", { name: "Back to Inbox" });
    await untilFocused(() => back, "Back is before the heading");
    await expectBackWhole(back);
    await userEvent.keyboard("{Enter}");
    await untilFocused(
      () => canvas.getByRole("row", { name: /^Opening hours › Release/ }),
      "Back returns to the row that was opened",
    );
    await expect(canvas.getByRole("navigation", { name: "Places" })).toBeVisible();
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
    await expect(canvas.getByRole("link", { name: "Inbox" })).not.toHaveAttribute(
      "aria-describedby",
    );
    await userEvent.tab();
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("link", { name: "Inbox" }),
      "past the computer button, Tab lands on the tab bar",
    );
    expectFocusInSight();
  },
};

/** The computer can't be reached: what it last sent is still read, and only a Deny is offered,
 *  to be sent when it can be (#9765). */
export const NotReached: Story = {
  args: { shown: { ...withAsks([INSTALL]), reached: false } satisfies Shown },
  play: async ({ canvas, userEvent }) => {
    await expect(canvas.getByRole("status")).toHaveTextContent(
      /can't be reached\. This is what it last sent/,
    );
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

/** Shows one of an open chat's tabs by the keyboard: the first is Conversation. */
async function toTab(keys: Keys, name: "Changes" | "Screen") {
  await keys.tab();
  await untilFocused(() => screen.getByRole("tab", { name: "Conversation" }), "the chat's tabs");
  await keys.keyboard(name === "Changes" ? "{ArrowRight}" : "{End}");
  const tab = () => screen.getByRole("tab", { name });
  await untilFocused(tab, name);
  // The tabs stand right under the bar, however little the one shown holds.
  const bar = tab().closest(".phone-page")?.querySelector(".phone-head");
  const gap = tab().getBoundingClientRect().top - (bar?.getBoundingClientRect().bottom ?? 0);
  await expect(Math.abs(gap)).toBeLessThanOrEqual(1);
}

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
    await toTab(userEvent, "Changes");
    const files = await changedFiles(canvas);
    await expectFingersTargets();
    await userEvent.tab();
    await untilFocused(() => files.getAllByRole("row")[0], "Tab lands on the first file");
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(() => files.getAllByRole("row")[1], "Down moves to the next file");
    expectFocusInSight();
  },
};

/** **The change of `site/footer.html` in its colours**: its language is loaded after it is drawn, so
 *  a picture taken before that has none. */
async function changeInColour(canvas: ReturnType<typeof within>) {
  const drawn = () => canvas.getByRole("textbox", { name: "site/footer.html, what changed" });
  await waitFor(
    () => {
      const parts = [...drawn().querySelectorAll(".cm-line span[class]")];
      return expect(parts.map((part) => part.textContent)).toContain("footer");
    },
    { timeout: 10_000 },
  );
}

/** One file's change, in one column, its long lines broken. */
export const AFilesChange: Story = {
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await toTab(userEvent, "Changes");
    const files = await changedFiles(canvas);
    await userEvent.tab();
    await untilFocused(() => files.getAllByRole("row")[0], "the first file");
    await userEvent.keyboard("{Enter}");
    await untilPageOpened("site/footer.html");
    const drawn = () => canvas.getByRole("textbox", { name: "site/footer.html, what changed" });
    await waitFor(() => expect(drawn()).toBeVisible(), { timeout: 10_000 });
    // What was there is drawn over what replaced it, and nothing scrolls sideways.
    const change = canvas.getByRole("group", { name: "What changed in site/footer.html" });
    await expect(change).toHaveTextContent("/contact-us");
    const scroller = drawn().closest(".cm-scroller");
    if (scroller === null) throw new Error("the change is drawn in no scroller");
    await expect(scroller.scrollWidth).toBeLessThanOrEqual(scroller.clientWidth);
    await changeInColour(canvas);
    await userEvent.tab();
    await untilFocused(drawn, "Tab reaches the change");
  },
};

/** A chat's screen, its secrets masked by the home. */
export const AScreen: Story = {
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await toTab(userEvent, "Screen");
    const region = await canvas.findByRole("region", { name: "The screen of Footer links" });
    await waitFor(() => expect(region).toHaveTextContent("deploy --key *** --dry-run"));
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Show earlier lines" }),
      "Tab reaches the lines above the screen",
    );
    await userEvent.tab();
    await untilFocused(() => region, "Tab reaches the screen");
    expectFocusInSight();
  },
};

/** What scrolled off a chat's screen, read a page at a time, above the screen itself. */
export const AScreensEarlierLines: Story = {
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await toTab(userEvent, "Screen");
    await canvas.findByRole("region", { name: "The screen of Footer links" });
    await userEvent.tab();
    await userEvent.keyboard("{Enter}");
    const above = await canvas.findByRole("region", { name: "Earlier lines of Footer links" });
    await waitFor(() => expect(above).toHaveTextContent("added 212 packages in 9s"));
    await userEvent.tab();
    await untilFocused(() => above, "Tab reaches the earlier lines");
    expectFocusInSight();
  },
};

/** A screen this phone follows no more is not left there, and is followed again when asked. */
export const AScreenNoLongerFollowed: Story = {
  args: {
    home: sampleHome({
      screen: ((_chat, told) => {
        told({ is: "ended" });
        return () => undefined;
      }) satisfies Home["screen"],
    }),
  },
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await toTab(userEvent, "Screen");
    await waitFor(() =>
      expect(canvas.getByText("This phone no longer follows the screen")).toBeVisible(),
    );
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Follow it again" }),
      "Tab reaches the way on",
    );
    expectFocusInSight();
  },
};

/** A screen holding a value that can't be masked is not shown, and says where to read it. */
export const AScreenNotMasked: Story = {
  args: {
    home: sampleHome({
      screen: ((_chat, told) => {
        told({ is: "withheld" });
        return () => undefined;
      }) satisfies Home["screen"],
    }),
  },
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await toTab(userEvent, "Screen");
    await waitFor(() => expect(canvas.getByText("This screen can't be shown here")).toBeVisible());
    await userEvent.keyboard("{Home}");
    await untilFocused(
      () => canvas.getByRole("tab", { name: "Conversation" }),
      "Home goes back to the conversation",
    );
    await userEvent.keyboard("{End}");
    await untilFocused(() => canvas.getByRole("tab", { name: "Screen" }), "End to the screen");
    await waitFor(() => expect(canvas.getByText("This screen can't be shown here")).toBeVisible());
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Try again" }),
      "Tab reaches the way on",
    );
    expectFocusInSight();
  },
};

/** The screen of a chat from before what the home knows of its secrets: the way to it, and no Try
 *  again. */
export const AScreenFromBefore: Story = {
  args: {
    home: sampleHome({
      screen: ((_chat, told) => {
        told({ is: "withheld", fromBefore: true });
        return () => undefined;
      }) satisfies Home["screen"],
    }),
  },
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await toTab(userEvent, "Screen");
    await waitFor(() => expect(canvas.getByText(/press Show on phones/)).toBeVisible());
    await expect(canvas.queryByRole("button", { name: "Try again" })).toBeNull();
    await untilFocused(
      () => canvas.getByRole("tab", { name: "Screen" }),
      "The tab keeps the keyboard",
    );
    expectFocusInSight();
  },
};

/** The changes of such a chat, which are read once: Try again reads them after the press. */
export const ChangesFromBefore: Story = {
  args: {
    home: sampleHome({ changes: () => Promise.resolve({ masked: false, fromBefore: true }) }),
  },
  play: async ({ canvas, userEvent }) => {
    await openFooter(userEvent);
    await toTab(userEvent, "Changes");
    await waitFor(() => expect(canvas.getByText(/press Show on phones/)).toBeVisible());
    await untilFocused(
      () => canvas.getByRole("tab", { name: "Changes" }),
      "The tab keeps the keyboard",
    );
    expectFocusInSight();
  },
};

/**
 * **The Chats tab**: the large title and the chats; a chat opened from it is pushed with no tab
 * bar and Back says "Chats", and the Inbox keeps where it was meanwhile.
 */
export const Chats: Story = {
  play: async ({ canvas, userEvent }) => {
    await toChats(userEvent);
    await expectFingersTargets();
    await expect(canvas.getByRole("link", { name: "Chats" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    await openRow(userEvent, "Chats", /^Footer links/, "Footer links");
    await expect(canvas.queryByRole("navigation", { name: "Places" })).toBeNull();
    const back = canvas.getByRole("button", { name: "Back to Chats" });
    await expect(back).toHaveTextContent("Chats");
    await userEvent.tab({ shift: true });
    await untilFocused(() => back, "Back is before the heading");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await untilFocused(
      () => canvas.getByRole("row", { name: /^Footer links/ }),
      "Back returns to the chat's row",
    );
  },
};

/** The rows of a list of chats. */
const chatRows = (list: string) =>
  within(screen.getByRole("grid", { name: list })).getAllByRole("row");

/**
 * **The chats grouped** (#9916), as a home of protocol 1.4 sends them: each project a section,
 * each workspace a group that folds with its count, waiting first; each task one step in under
 * the chat that started it, "Task waits" at the start of the line of a chat whose task waits, and
 * the done chats folded into one line. Tab goes from search to the project filter to the first
 * group; the keyboard folds and unfolds a group, and unfolds the done chats.
 */
export const ChatsGrouped: Story = {
  args: { shown: GROUPED },
  play: async ({ canvas, userEvent }) => {
    await toChats(userEvent);
    await expectFingersTargets();
    await expect(canvas.getByRole("heading", { level: 2, name: "shop" })).toBeVisible();
    await expect(canvas.getByRole("heading", { level: 2, name: "website" })).toBeVisible();
    await expect(canvas.getByText("Task waits")).toBeVisible();
    const search = canvas.getByRole("searchbox", { name: "Search chats" });
    search.focus();
    await untilFocused(() => search, "search");
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: /Project/ }),
      "then to the project filter",
    );
    await userEvent.tab();
    const checkout = canvas.getByRole("row", { name: "checkout, 3" });
    await untilFocused(() => checkout, "then to the first group");
    // The family says whether a fold is open on its row's cell.
    const said = within(checkout).getByRole("gridcell");
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(said).toHaveAttribute("aria-expanded", "false"));
    await expect(canvas.queryByRole("row", { name: /^Order page/ })).toBeNull();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(said).toHaveAttribute("aria-expanded", "true"));
    await expect(canvas.getByRole("row", { name: /^Order page/ })).toBeVisible();
    const done = within(canvas.getByRole("grid", { name: "Chats in website" })).getByRole("row", {
      name: "1 done",
    });
    done.focus();
    await untilFocused(() => done, "the done chats' line");
    await userEvent.keyboard("{Enter}");
    await waitFor(() =>
      expect(canvas.getByRole("row", { name: /^Footer links, Chat, Done\./ })).toBeVisible(),
    );
    expectFocusInSight();
  },
};

/**
 * **Search** finds chats by their last line too, as one flat list, waiting first, with where each
 * is under its name; and says what it looks in when nothing matches.
 */
export const ChatsFound: Story = {
  args: { shown: GROUPED },
  play: async ({ canvas, userEvent }) => {
    await toChats(userEvent);
    const search = canvas.getByRole("searchbox", { name: "Search chats" });
    await userEvent.type(search, "nowhere");
    await expect(canvas.getByText("No chat matches “nowhere”")).toBeVisible();
    await userEvent.clear(search);
    await userEvent.type(search, "rounding");
    await waitFor(() =>
      expect(chatRows("Chats found").map((one) => one.getAttribute("aria-label"))).toEqual([
        "Tax rounding, Task, Waiting on you. shop › checkout",
        "Cart totals, Chat, Waiting on a chat. shop › checkout",
      ]),
    );
    await expectFingersTargets();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: /Project/ }), "the filter");
    await userEvent.tab();
    await untilFocused(() => chatRows("Chats found")[0], "then the first chat found");
    expectFocusInSight();
  },
};

/**
 * **What the window sends today** (#10130): no Chat state and no time, so no row draws a mark or
 * a time, and each says in words whether it runs. A chat waits for you only by an ask from it.
 */
export const ChatsAsTheWindowSendsThem: Story = {
  args: { shown: GROUPED_TODAY },
  play: async ({ canvas, canvasElement, userEvent }) => {
    await toChats(userEvent);
    await expect(canvasElement.querySelector('.phone [data-scope="chat-mark"]')).toBeNull();
    await expect(canvas.queryByText("Task waits")).toBeNull();
    const order = canvas.getByRole("row", { name: /^Order page, Chat, Running\./ });
    order.focus();
    await untilFocused(() => order, "the first chat");
    expectFocusInSight();
  },
};

/** **The Inbox's rows wear their chat's mark** where the home sends its Chat state. */
export const InboxWithMarks: Story = {
  args: { shown: GROUPED },
  play: async ({ canvas, userEvent }) => {
    const first = within(canvas.getByRole("grid", { name: "Waiting for you" })).getAllByRole(
      "row",
    )[0];
    await expect(first?.querySelector('[data-scope="chat-mark"]')).not.toBeNull();
    await expectFingersTargets();
    await userEvent.tab();
    await userEvent.tab();
    await untilFocused(() => first, "Tab lands on what waits first");
    expectFocusInSight();
  },
};

/** Opens the menu of the row that has the keyboard, and answers it once it has the keyboard. */
async function menuOfRow(keys: Keys) {
  await keys.keyboard("{Shift>}{F10}{/Shift}");
  const menu = await screen.findByRole("menu");
  const first = within(menu).getAllByRole("menuitem")[0];
  await untilFocused(() => first, "the menu opens on its first item");
  // It has the keyboard while it still fades in.
  await waitFor(() => expect(first).toBeVisible());
  return within(menu);
}

/** **An ask seen and one snoozed** (#10102), as the computer sends them: a seen ask still waits,
 *  with its badge, and is offered Snooze alone; a snoozed one is listed apart and not counted. */
export const AnAskSeenAndOneSnoozed: Story = {
  args: {
    shown: {
      ...SHOWN,
      snapshot: {
        ...SHOWN.snapshot,
        marks: {
          seen: [{ project: INSTALL.project, ask: INSTALL.ask }],
          snoozed: [{ project: PUSH.project, ask: PUSH.ask, until: NOW + 5_400 }],
        },
      },
    },
  },
  decorators: [pinnedNow(new Date(NOW * 1000).toISOString())],
  play: async ({ canvas, userEvent }) => {
    await expect(canvas.getByRole("link", { name: "Inbox" })).toHaveAccessibleDescription(
      "2 asks wait for you",
    );
    const waiting = within(canvas.getByRole("grid", { name: "Waiting for you" }));
    const seen = waiting.getByRole("row", { name: /^Order page: .*\. Seen/ });
    await expect(within(seen).getByText("Seen")).toBeVisible();
    const snoozed = within(canvas.getByRole("grid", { name: "Snoozed" })).getByRole("row");
    await expect(snoozed).toHaveAccessibleName(/^Opening hours › Release: .*Snoozed until/);
    await expectFingersTargets();
    seen.focus();
    await untilFocused(() => seen, "the seen ask");
    const menu = await menuOfRow(userEvent);
    await expect(menu.queryByRole("menuitem", { name: "Mark seen" })).toBeNull();
    await expect(menu.getByRole("menuitem", { name: "Snooze…" })).toBeVisible();
    await userEvent.keyboard("{Escape}");
    await untilFocused(() => seen, "Esc closes the menu, back on the row");
    expectFocusInSight();
  },
};

/** **Only a snoozed ask is listed** (#10455): the Inbox says that nothing else waits, and the row's
 *  menu snoozes it for another time. */
export const OnlyASnoozedAsk: Story = {
  args: {
    shown: {
      ...SHOWN,
      snapshot: {
        ...withAsks([INSTALL]).snapshot,
        finished: [],
        marks: {
          snoozed: [{ project: INSTALL.project, ask: INSTALL.ask, until: NOW + 5_400 }],
        },
      },
    },
  },
  decorators: [pinnedNow(new Date(NOW * 1000).toISOString())],
  play: async ({ canvas, userEvent }) => {
    await expect(canvas.getByText("Nothing else waits for you")).toBeVisible();
    await expectFingersTargets();
    const snoozed = within(canvas.getByRole("grid", { name: "Snoozed" })).getByRole("row");
    await userEvent.tab();
    await userEvent.tab();
    await untilFocused(() => snoozed, "past the computer button, Tab lands on the snoozed ask");
    expectFocusInSight();
    const menu = await menuOfRow(userEvent);
    await expect(menu.getByRole("menuitem", { name: "Snooze…" })).toBeVisible();
    await userEvent.keyboard("{Escape}");
    await untilFocused(() => snoozed, "Esc closes the menu, back on the row");
  },
};

/** The phone, whose computer is lost as a mark is sent to it. */
function LosesItsComputer(args: ComponentProps<typeof Phone>) {
  const [reached, setReached] = useState(true);
  const act: Home["act"] = () => {
    setReached(false);
    return never();
  };
  return <Phone {...args} shown={{ ...args.shown, reached }} home={{ ...args.home, act }} />;
}

/** **A mark whose answer had not come when the computer was lost** (#10455): the Inbox says it is
 *  late, until it is dismissed. */
export const AMarkIsLate: Story = {
  render: (args) => <LosesItsComputer {...args} />,
  play: async ({ canvas, userEvent }) => {
    const order = canvas.getByRole("row", { name: /^Order page/ });
    order.focus();
    await untilFocused(() => order, "the ask");
    await menuOfRow(userEvent);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.getByText(/^This mark is late/)).toBeVisible());
    await untilFocused(() => order, "the menu closes, back on the row");
    await pictureNow();
    const dismiss = canvas.getByRole("button", { name: /Dismiss/ });
    await userEvent.tab({ shift: true });
    await untilFocused(() => dismiss, "Shift+Tab moves to the notice's Dismiss");
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.queryByText(/^This mark is late/)).toBeNull());
  },
};

/** **How long to snooze an ask** (#10102), asked in a sheet that the row's menu opens as a swipe
 *  right does: each answer is a finger's, and Cancel is the first. */
export const SnoozingAnAsk: Story = {
  play: async ({ canvas, userEvent }) => {
    // The sheet is the window's width, so the window is a phone's: a narrow one first.
    await inAWindow(375, 812);
    const order = canvas.getByRole("row", { name: /^Order page/ });
    order.focus();
    await untilFocused(() => order, "the ask");
    const menu = await menuOfRow(userEvent);
    await expect(menu.getByRole("menuitem", { name: "Mark seen" })).toBeVisible();
    await userEvent.keyboard("{ArrowDown}");
    await untilFocused(() => menu.getByRole("menuitem", { name: "Snooze…" }), "then Snooze…");
    await userEvent.keyboard("{Enter}");
    const sheet = await screen.findByRole("dialog", { name: "Snooze Order page?" });
    const answers = within(sheet).getAllByRole("button");
    await expect(answers.map((one) => one.textContent)).toEqual([
      "Cancel",
      "Until tomorrow",
      "For 1 hour",
    ]);
    await untilFocused(() => answers[0], "the sheet opens with the keyboard on Cancel");
    // It rises from the bottom edge: its answers are in sight once it stands on it.
    await waitFor(() =>
      expect(Math.abs(sheet.getBoundingClientRect().bottom - window.innerHeight)).toBeLessThan(1),
    );
    for (const one of answers) {
      const box = one.getBoundingClientRect();
      await expect(box.height).toBeGreaterThanOrEqual(44);
      await expect(box.left).toBeGreaterThanOrEqual(0);
      await expect(box.right).toBeLessThanOrEqual(window.innerWidth);
      await expect(one.scrollWidth).toBeLessThanOrEqual(one.clientWidth);
    }
    await userEvent.tab();
    await untilFocused(() => answers[1], "Tab moves to Until tomorrow");
    await userEvent.tab();
    await untilFocused(() => answers[2], "then to For 1 hour");
    expectFocusInSight();
    // Wide enough for the whole of the story's phone, for its picture.
    await inAWindow(414, 874);
    await waitFor(() =>
      expect(Math.abs(sheet.getBoundingClientRect().bottom - window.innerHeight)).toBeLessThan(1),
    );
    await pictureNow();
  },
};

/**
 * **Chats that are stuck or failed** (#10103) stand between the asks and the finished work, each a
 * row as Chats draws it, and open the chat.
 */
export const InboxStuckOrFailed: Story = {
  args: { shown: TROUBLED },
  play: async ({ canvas, userEvent }) => {
    const trouble = within(canvas.getByRole("grid", { name: "Stuck or failed" }));
    const [stuck, failed] = trouble.getAllByRole("row");
    await expect(stuck).toHaveAccessibleName(/^Round prices to 0\.05, Chat, Stuck\?/);
    await expect(failed).toHaveAccessibleName(/^Footer colours, Chat, Failed/);
    await expectFingersTargets();
    await openRow(userEvent, "Stuck or failed", /^Footer colours/, "Footer colours");
    await userEvent.tab({ shift: true });
    await untilFocused(() => canvas.getByRole("button", { name: "Back to Inbox" }), "Back");
    await userEvent.keyboard("{Enter}");
    await untilFocused(
      () => canvas.getByRole("row", { name: /^Footer colours/ }),
      "Back returns to the row that was opened",
    );
    expectFocusInSight();
  },
};

/** A name no phone has room for on one line, nor on two at the accessibility sizes. */
const LONG = "Move the opening hours and the holiday closures into one shared settings page";

/** The grouped home with a long name on a high-risk ask, on finished work and on a chat. */
const LONG_NAMES: Shown = {
  ...GROUPED,
  snapshot: {
    ...GROUPED.snapshot,
    asks: [{ ...PUSH, chain: [LONG, "Release"] }, INSTALL],
    chats: GROUPED.snapshot.chats.map((one) =>
      one.name === "Footer links" || one.name === "Order page" ? { ...one, name: LONG } : one,
    ),
  },
};

/**
 * **A row's mark, name and time are on one line** (#10128): the mark at its start, the time at its
 * end, each beside the name's first line, whole and never wrapped, and the preview under the name.
 * The name has `lines` lines at most, then "…". In the phone design's sizes: the name in the body
 * role, the preview and the time in the secondary one.
 */
async function expectOnOneLine(row: HTMLElement, { body, lines }: { body: number; lines: 1 | 2 }) {
  const part = (name: string) => {
    const found = row.querySelector<HTMLElement>(`[data-scope="list"][data-part="${name}"]`);
    if (found === null) throw new Error(`the row has no ${name}`);
    return found;
  };
  const sizeOf = (one: HTMLElement) => parseFloat(getComputedStyle(one).fontSize);
  const [mark, name, time, under] = ["lead", "label", "trail", "below"].map(part);
  // A line as the theme draws it: its height is the theme's, and the density's.
  const line = parseFloat(getComputedStyle(name).lineHeight);
  const box = row.getBoundingClientRect();
  const [marked, named, timed, below] = [mark, name, time, under].map((one) =>
    one.getBoundingClientRect(),
  );
  await expect(named.height).toBeLessThanOrEqual(line * lines + 2);
  // By what it holds: its box is one line tall whatever is in it.
  await expect(time.scrollHeight).toBeLessThanOrEqual(line + 2);
  const first = named.top + line / 2;
  for (const one of [marked, timed])
    await expect(Math.abs((one.top + one.bottom) / 2 - first)).toBeLessThanOrEqual(3);
  await expect(marked.right).toBeLessThanOrEqual(named.left);
  await expect(named.right).toBeLessThanOrEqual(timed.left);
  const room = parseFloat(getComputedStyle(row).paddingInlineEnd);
  await expect(timed.right).toBeCloseTo(box.right - room, 0);
  await expect(below.top).toBeGreaterThanOrEqual(named.bottom - 1);
  await expect(below.left).toBeCloseTo(named.left, 0);

  await expect(sizeOf(name)).toBeCloseTo(body, 0);
  for (const one of [time, under]) await expect(sizeOf(one)).toBeCloseTo((body * 12) / 13, 0);
}

/** Every row whose name is too long, in the lists drawn now. */
const longRows = () => screen.getAllByRole("row", { name: new RegExp(`^${LONG}`) });

/** The Inbox's long names at one of the phone's text sizes. */
const longNamesAtTheSize = (body: number, lines: 1 | 2): Story => ({
  args: { shown: LONG_NAMES },
  decorators: [atAPhonesTextSize(body)],
  play: async ({ canvas, userEvent }) => {
    const rows = longRows();
    await expect(rows).toHaveLength(2);
    for (const row of rows) await expectOnOneLine(row, { body, lines });
    // The risk is said under the name, where it takes none of its room.
    await expect(canvas.getByText("High risk").closest('[data-part="below"]')).not.toBeNull();
    await expectFingersTargets();
    expectReadableAtTwiceTheText(rows);
    await userEvent.tab();
    await userEvent.tab();
    await untilFocused(
      () => within(canvas.getByRole("grid", { name: "Waiting for you" })).getAllByRole("row")[0],
      "Tab lands on what waits first",
    );
    expectFocusInSight();
  },
});

/** **A long name gives way** to its mark and its time, on one line. */
export const LongNames = longNamesAtTheSize(PHONE_BODIES.default, 1);

/** At the accessibility sizes a long name takes two lines, its mark and time beside the first. */
export const LongNamesAtAnAccessibilityText = longNamesAtTheSize(PHONE_BODIES.accessibility, 2);

/** **A long name in Chats** is drawn as the Inbox draws one. */
export const LongNamesInChats: Story = {
  args: { shown: LONG_NAMES },
  play: async ({ userEvent }) => {
    await toChats(userEvent);
    const [row] = longRows();
    await expectOnOneLine(row, { body: PHONE_BODIES.default, lines: 1 });
    row.focus();
    await untilFocused(() => row, "the long name's row");
    expectFocusInSight();
  },
};

/** The grouped chats at one of the phone's text sizes: every target a finger's, nothing
 *  scrolled sideways, search and the filter each on its own line. */
const chatsAtTheSize = (body: number): Story => ({
  args: { shown: GROUPED },
  decorators: [atAPhonesTextSize(body)],
  play: async ({ canvas, userEvent }) => {
    await toChats(userEvent);
    await expectFingersTargets();
    expectReadableAtTwiceTheText(chatRows("Chats in shop"));
    const search = canvas.getByRole("searchbox", { name: "Search chats" });
    const filter = canvas.getByRole("button", { name: /Project/ });
    await expect(filter.getBoundingClientRect().top).toBeGreaterThanOrEqual(
      search.getBoundingClientRect().bottom,
    );
    search.focus();
    await untilFocused(() => search, "search");
    expectFocusInSight();
  },
});

/** The grouped chats at the default text size: body 17. */
export const ChatsAtTheDefaultText = chatsAtTheSize(PHONE_BODIES.default);

/** The grouped chats at the larger text sizes: body 21. */
export const ChatsAtALargerText = chatsAtTheSize(PHONE_BODIES.larger);

/** The grouped chats at the accessibility text sizes: body 28. */
export const ChatsAtAnAccessibilityText = chatsAtTheSize(PHONE_BODIES.accessibility);

const FOLDED_TASKS = /^5 tasks under Payment tests/;

/** Unfolds a fold's line by the keyboard, and waits for the row it brings. */
async function unfold(keys: Keys, line: RegExp, brings: RegExp) {
  const row = screen.getByRole("row", { name: line });
  row.focus();
  await untilFocused(() => row, `the line ${String(line)}`);
  await keys.keyboard("{Enter}");
  await waitFor(() => expect(screen.getByRole("row", { name: brings })).toBeVisible());
}

/**
 * **The row with the keyboard stands in the middle**, and stays: each engine scrolls to a focused row
 * its own way, or not at all if it was in sight, so where a picture ends would differ run to run.
 */
async function inTheMiddle(row: HTMLElement) {
  let was: number | undefined;
  await waitFor(async () => {
    row.scrollIntoView({ block: "center" });
    await new Promise(requestAnimationFrame);
    await new Promise(requestAnimationFrame);
    const top = row.getBoundingClientRect().top;
    const stays = top === was;
    was = top;
    if (!stays) throw new Error("still scrolling");
  });
}

/**
 * **A chat's tasks' own tasks fold into one line** (#9915), which counts all that is inside and says how
 * it stands. Drawn as the tab opens, once the keyboard has unfolded one and folded it again.
 */
export const ChatsWithTasksFolded: Story = {
  args: { shown: NESTED },
  play: async ({ canvas, userEvent }) => {
    await toChats(userEvent);
    await expectFingersTargets();
    const line = canvas.getByRole("row", { name: FOLDED_TASKS });
    await expect(line).toHaveAccessibleName(
      "5 tasks under Payment tests, 1 waiting on you, 1 failed, 2 working",
    );
    await unfold(userEvent, FOLDED_TASKS, /^Card declines, Task, level 3/);
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(canvas.queryByRole("row", { name: /^Card declines/ })).toBeNull());
    expectFocusInSight();
  },
};

/** The same tree with every line unfolded by the keyboard, five levels in. */
const tasksUnfoldedAtTheSize = (body: number): Story => ({
  args: { shown: NESTED },
  decorators: [atAPhonesTextSize(body)],
  play: async ({ canvas, userEvent }) => {
    await toChats(userEvent);
    await unfold(userEvent, FOLDED_TASKS, /^Card declines/);
    await unfold(userEvent, /^2 tasks under Card declines/, /^Retry timing/);
    await unfold(userEvent, /^1 task under Retry timing/, /^Clock in tests, Task, level 5/);
    await unfold(userEvent, /^1 task under Address form/, /^Postcode lookup/);
    await expectFingersTargets();
    expectReadableAtTwiceTheText(chatRows("Chats"));
    // Two steps are drawn at the accessibility sizes, and the level is said in words past them.
    const deepest = within(canvas.getByRole("row", { name: /^Clock in tests/ })).getByText(
      "Level 5 ·",
    );
    if (body === PHONE_BODIES.accessibility) await expect(deepest).toBeVisible();
    else await expect(deepest).not.toBeVisible();
    await inTheMiddle(canvas.getByRole("row", { name: /^1 task under Address form/ }));
    expectFocusInSight();
  },
});

/** Every level unfolded at the default text size. */
export const ChatsWithTasksUnfolded = tasksUnfoldedAtTheSize(PHONE_BODIES.default);

/** Every level unfolded at the accessibility text sizes: two steps, then the level in words. */
export const ChatsWithTasksAtAnAccessibilityText = tasksUnfoldedAtTheSize(
  PHONE_BODIES.accessibility,
);

/** Opens the sheet of an open chat's tasks by the keyboard, which is then on the chat's own row. */
async function openTasks(keys: Keys, line: RegExp, here: RegExp) {
  const button = screen.getByRole("button", { name: line });
  button.focus();
  await untilFocused(() => button, "the line for the chat's tasks");
  await keys.keyboard("{Enter}");
  const sheet = await screen.findByRole("dialog");
  await untilFocused(
    () => within(sheet).getByRole("row", { name: here }),
    "the sheet opens with the keyboard on the chat you are in",
  );
  // It rises from under the window's edge, so its rows are out of sight until it has.
  await untilSettled(sheet.closest('[data-scope="dialog"][data-part="scrim"]') ?? sheet);
  return sheet;
}

/**
 * **An open task says whose it is, and opens the whole tree** (#9915), at the task you are in, unfolded
 * to it, to its own tasks and to what waits for you. Drawn with the sheet open.
 */
const taskSheetAtTheSize = (body: number): Story => ({
  args: { shown: NESTED },
  decorators: [atAPhonesTextSize(body)],
  parameters: { screenshot: "page" },
  play: async ({ userEvent }) => {
    // The sheet is the window's width, so the window is a phone's.
    await inAWindow(414, 874);
    await toChats(userEvent);
    await openRow(userEvent, "Chats", /^Payment tests/, "Payment tests");
    await expectFingersTargets();
    const sheet = await openTasks(
      userEvent,
      /^In Order page · 5 tasks below/,
      /^Payment tests, Task, level 2/,
    );
    await expect(sheet).toHaveAccessibleName("9 tasks in Order page");
    // The sheet rises before it is all in sight.
    await waitFor(() => expect(within(sheet).getByText("You are here")).toBeVisible());
    await expect(within(sheet).getByRole("row", { name: /^Retry timing/ })).toBeVisible();
    expectFocusInSight();
  },
});

/** The sheet at the default text size. */
export const TasksOfAChat = taskSheetAtTheSize(PHONE_BODIES.default);

/** The sheet at the accessibility text sizes. */
export const TasksOfAChatAtAnAccessibilityText = taskSheetAtTheSize(PHONE_BODIES.accessibility);

/**
 * **A press in the sheet switches to that chat** (#9915), in the open one's place: the keyboard is on
 * its heading, and Back still goes to Chats. Drawn on the task switched to.
 */
export const SwitchedToATask: Story = {
  args: { shown: NESTED },
  play: async ({ canvas, userEvent }) => {
    await toChats(userEvent);
    await openRow(userEvent, "Chats", /^Order page/, "Order page");
    await openTasks(userEvent, /^9 tasks/, /^Order page, Chat/);
    await userEvent.keyboard("{ArrowDown}{ArrowDown}{Enter}");
    await untilPageOpened("Payment tests");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await expect(canvas.getByRole("button", { name: "Back to Chats" })).toBeVisible();
  },
};

/** **Settings is the computer button's**, pushed over the tab it was opened from. Drawn open. */
export const Settings: Story = {
  play: async ({ canvas, userEvent }) => {
    await userEvent.tab();
    const computer = canvas.getByRole("button", { name: "Your computer and settings" });
    await untilFocused(() => computer, "the computer button");
    await userEvent.keyboard("{Enter}");
    await untilPageOpened("Settings");
    await expect(canvas.getByRole("group", { name: "Studio Mac" })).toBeVisible();
    await expect(canvas.getByRole("button", { name: "Add a computer" })).toBeVisible();
    await expectFingersTargets();
    await userEvent.tab({ shift: true });
    await untilFocused(
      () => canvas.getByRole("button", { name: "Back to Inbox" }),
      "Back goes to the Inbox",
    );
    expectFocusInSight();
    await userEvent.keyboard("{Enter}");
    await untilFocused(() => computer, "Back returns to the computer button");
    await userEvent.keyboard("{Enter}");
    await untilPageOpened("Settings");
  },
};

/** Opens New chat from the Chats tab by the keyboard, and writes its first message. */
async function writeANewChat(keys: Keys) {
  await toChats(keys);
  const start = screen.getByRole("button", { name: "New chat" });
  start.focus();
  await untilFocused(() => start, "the New chat button");
  await keys.keyboard("{Enter}");
  await untilPageOpened("New chat");
  const page = within(screen.getByRole("region", { name: "New chat" }));
  await keys.tab();
  await untilFocused(
    () => page.getByRole("button", { name: /Project/ }),
    "the project comes first",
  );
  expectFocusInSight();
  await keys.tab();
  await untilFocused(() => page.getByRole("textbox", { name: "Message" }), "then the message");
  await keys.keyboard("Fix the broken links in the footer");
  await keys.tab();
  await untilFocused(() => page.getByRole("button", { name: "Start chat" }), "then Start chat");
  expectFocusInSight();
  return page;
}

/**
 * **Starting a chat** (#9914): New chat is on the Chats tab where the computer takes a start from
 * a phone. The project, then the first message, then Start chat. Drawn ready to start.
 */
export const ANewChat: Story = {
  args: { shown: STARTS },
  play: async ({ userEvent }) => {
    await writeANewChat(userEvent);
    await expectFingersTargets();
  },
};

/** A start the computer refused: why, under the message, which is kept. */
export const ANewChatNotStarted: Story = {
  args: {
    shown: STARTS,
    home: sampleHome({
      act: () =>
        Promise.resolve({
          class: "nothing_done",
          outcome: {
            refused: {
              why: "the harness profile 'work' is not approved on your computer. Start a chat on it there once to approve it",
            },
          },
        }),
    }),
  },
  play: async ({ userEvent }) => {
    const page = await writeANewChat(userEvent);
    await userEvent.keyboard("{Enter}");
    await page.findByText(/^Your computer didn't start it/);
    await expect(page.getByRole("textbox", { name: "Message" })).toHaveValue(
      "Fix the broken links in the footer",
    );
  },
};

/**
 * A chat the computer started and has not listed yet, once it was waited for: what the screen
 * says, and Go to Chats. Its wait is let pass at once, so its picture is of this alone.
 */
export const ANewChatNotListedYet: Story = {
  args: { shown: STARTS },
  play: async ({ userEvent }) => {
    const page = await writeANewChat(userEvent);
    const later = window.setTimeout.bind(window);
    const waits = spyOn(window, "setTimeout").mockImplementation(((
      run: () => void,
      ms?: number,
      ...rest: unknown[]
    ) => later(run, ms === LISTED_WITHIN ? 0 : ms, ...rest)) as typeof window.setTimeout);
    try {
      await userEvent.keyboard("{Enter}");
      await page.findByText(/hasn't listed it yet/);
    } finally {
      waits.mockRestore();
    }
    const go = page.getByRole("button", { name: "Go to Chats" });
    go.focus();
    await untilFocused(() => go, "Go to Chats takes the keyboard");
    expectFocusInSight();
    await expectFingersTargets();
  },
};

/** New chat at an accessibility text size: nothing is cut, and Start chat stays in reach. */
export const ANewChatAtAnAccessibilityText: Story = {
  args: { shown: STARTS },
  decorators: [atAPhonesTextSize(PHONE_BODIES.accessibility)],
  play: async ({ userEvent }) => {
    await writeANewChat(userEvent);
    await expectFingersTargets();
  },
};

/** A chat whose name is longer than Back has room for: Back says "Back", and is heard whole. */
export const ALongBack: Story = {
  args: {
    shown: {
      ...SHOWN,
      snapshot: {
        ...SHOWN.snapshot,
        chats: SHOWN.snapshot.chats.map((one) =>
          one.name === "Footer links" ? { ...one, name: "Footer links and the legal pages" } : one,
        ),
      },
    },
  },
  play: async ({ canvas, userEvent }) => {
    await toChats(userEvent);
    await openRow(userEvent, "Chats", /^Footer links and/, "Footer links and the legal pages");
    await toTab(userEvent, "Changes");
    const files = await changedFiles(canvas);
    await userEvent.tab();
    await untilFocused(() => files.getAllByRole("row")[0], "the first file");
    await userEvent.keyboard("{Enter}");
    await untilPageOpened("site/footer.html");
    const back = await canvas.findByRole("button", {
      name: "Back to Footer links and the legal pages",
    });
    await expect(back).toHaveTextContent(/^Back$/);
    await changeInColour(canvas);
    await userEvent.tab({ shift: true });
    await untilFocused(() => back, "Back");
    expectFocusInSight();
  },
};

/** A finger at a pushed screen's left edge, on `from`: a way to put it `x` px from the edge. */
function finger(from: Element) {
  const page = from.closest(".phone-page");
  if (page === null) throw new Error("the finger is on no screen");
  const box = page.getBoundingClientRect();
  return (type: string, x: number) =>
    from.dispatchEvent(
      new PointerEvent(type, {
        bubbles: true,
        cancelable: true,
        pointerId: 7,
        pointerType: "touch",
        // A finger's own size: one with none is taken for a screen reader's press.
        width: 20,
        height: 20,
        clientX: box.left + x,
        clientY: box.top + box.height / 2,
      }),
    );
}

/** A finger at a pushed screen's left edge, carried `to` px and let go. */
function swipeBack(page: Element, to: number) {
  const at = finger(page);
  at("pointerdown", 8);
  for (let x = 24; x <= to; x += 24) at("pointermove", x);
  at("pointerup", to);
}

/**
 * **Swiping from the left edge goes back**, as Back does: a short slide leaves the screen where
 * it was, and one past a third of its width goes back to the row it was opened from.
 */
export const SwipeBack: Story = {
  play: async ({ canvas, userEvent }) => {
    await openInstall(userEvent);
    const page = () => canvas.getByRole("region", { name: "Order page" });
    swipeBack(page(), 60);
    await expect(page()).toBeVisible();
    swipeBack(page(), 260);
    await untilFocused(
      () => canvas.getByRole("row", { name: /^Order page/ }),
      "the swipe returns to the row that was opened",
    );
    expectFocusInSight();
  },
};

/**
 * **A swipe that starts on a button does not press it** (#10128): the button is let go as the
 * swipe begins, and a short one leaves the screen where it was.
 */
export const SwipeFromAButton: Story = {
  play: async ({ canvas, userEvent }) => {
    await openInstall(userEvent);
    const back = canvas.getByRole("button", { name: "Back to Inbox" });
    const at = finger(back);
    at("pointerdown", 12);
    await waitFor(() => expect(back).toHaveAttribute("data-pressed"));
    at("pointermove", 40);
    await waitFor(() => expect(back).not.toHaveAttribute("data-pressed"));
    at("pointerup", 40);
    // Let go, the screen slides back in to where it was.
    const page = canvas.getByRole("region", { name: "Order page" });
    await waitFor(() => expect(page).not.toHaveAttribute("data-moved"));
    await untilSettled(page);
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Allow once" }), "Allow once");
    await expect(page).toBeVisible();
    expectFocusInSight();
  },
};

/** **The large title gives way** as the list scrolls: the bar shows the small title and its line. */
export const LargeTitleGivesWay: Story = {
  decorators: [
    (Story) => (
      <div style={{ blockSize: 480 }}>
        <Story />
      </div>
    ),
    atAPhonesTextSize(PHONE_BODIES.accessibility),
  ],
  play: async ({ canvas, canvasElement, userEvent }) => {
    const large = canvas.getByRole("heading", { level: 1, name: "Inbox" });
    const bar = canvasElement.querySelector(".phone-tab:not([hidden]) .phone-head");
    const scroller = large.closest(".phone-scroll");
    if (bar === null || scroller === null) throw new Error("the Inbox has no bar or no scroll");
    await expect(bar).not.toHaveAttribute("data-scrolled");
    scroller.scrollTo({ top: scroller.scrollHeight });
    await waitFor(() => expect(bar).toHaveAttribute("data-scrolled"));
    await userEvent.tab();
    await untilFocused(
      () => canvas.getByRole("button", { name: "Your computer and settings" }),
      "the computer button stays in the bar",
    );
    expectFocusInSight();
  },
};

/** Each of the phone's three text sizes: every target a finger's, nothing scrolled sideways. */
const atTheSize = (body: number): Story => ({
  decorators: [atAPhonesTextSize(body)],
  play: async ({ canvas, userEvent }) => {
    await expectFingersTargets();
    expectNativeBars(["navigation bar", "tab bar"]);
    const rows = within(canvas.getByRole("grid", { name: "Waiting for you" })).getAllByRole("row");
    expectReadableAtTwiceTheText(rows);
    await userEvent.tab();
    await userEvent.tab();
    await untilFocused(() => rows[0], "Tab lands on what waits first");
    expectFocusInSight();
    await openInstall(userEvent);
    const back = canvas.getByRole("button", { name: "Back to Inbox" });
    await expectBackWhole(back);
    await userEvent.tab({ shift: true });
    await untilFocused(() => back, "Back");
    await userEvent.keyboard("{Enter}");
    await untilFocused(
      () => canvas.getByRole("row", { name: /^Order page/ }),
      "Back returns to the row",
    );
  },
});

/** The Inbox at the default text size: body 17. */
export const AtTheDefaultText = atTheSize(PHONE_BODIES.default);

/** The Inbox at the larger text sizes: body 21. */
export const AtALargerText = atTheSize(PHONE_BODIES.larger);

/** The Inbox at the accessibility text sizes: body 28. */
export const AtAnAccessibilityText = atTheSize(PHONE_BODIES.accessibility);

/**
 * **Where there is room, a tab's list and what it opened stand side by side**, the tab bar under
 * the list and Back to the tab not drawn. Each tab keeps what it opened, and pressing the tab
 * you are on closes it.
 */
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
    // Beside the list, the keyboard's place is shown on the heading it opens on.
    await expect(
      getComputedStyle(canvas.getByRole("heading", { level: 2, name: "Order page" })).outlineStyle,
    ).toBe("solid");
    await expect(canvas.getByRole("heading", { level: 1, name: "Inbox" })).toBeVisible();
    await expect(canvas.queryByRole("button", { name: "Back to Inbox" })).toBeNull();
    await userEvent.tab();
    await untilFocused(() => canvas.getByRole("button", { name: "Allow once" }), "Allow once");
    expectFocusInSight();
    // Chats has opened nothing; the Inbox kept its ask; the Inbox pressed again closes it.
    await toChats(userEvent);
    await expect(canvas.getByText("Nothing is open")).toBeVisible();
    const inbox = canvas.getByRole("link", { name: "Inbox" });
    await userEvent.click(inbox);
    await waitFor(() =>
      expect(canvas.getByRole("heading", { level: 2, name: "Order page" })).toBeVisible(),
    );
    await userEvent.click(inbox);
    await waitFor(() => expect(canvas.getByText("Nothing is open")).toBeVisible());
  },
};
