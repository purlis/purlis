// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

/** A chat's conversation on a phone (#9917, #10104): what each entry says, how older and newer
 *  ones are read, and what a finished chat's row says of it. Its look is its stories'. */
import { act, cleanup, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { Conversation, Entry, Finished, Home, PageOf, Read, Shown } from "./home";
import { Phone } from "./Phone";
import {
  FOOTER,
  FOOTER_TALK,
  longTalk,
  NOW,
  ORDER_TALK,
  pagesOf,
  RUNNING,
  sampleHome,
  sampleUnlock,
  SHOWN,
} from "./sample";

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function phone(shown: Shown, home: Partial<Home> = {}) {
  const held = sampleHome(home);
  const draw = (now: Shown) => (
    <Phone shown={now} home={held} unlock={sampleUnlock} settleMs={0} start="chats" />
  );
  const { rerender } = render(draw(shown));
  // The clock may be a test's own, so typing waits on nothing.
  const user = userEvent.setup({ delay: null });
  return { user, show: (now: Shown) => rerender(draw(now)) };
}

type Drawn = ReturnType<typeof phone>;
const openChat = (user: Drawn["user"], name: RegExp) =>
  user.click(screen.getByRole("row", { name }));
const messages = () => screen.findByRole("list", { name: "Messages" });
/** The chat's messages, as a reader has them. */
const said = async () => {
  const list = await messages();
  // An answer's own bullets are list items too, and no messages.
  return within(list)
    .getAllByRole("listitem")
    .filter((one) => one.parentElement === list)
    .map((one) => one.textContent ?? "");
};

/** `RUNNING`, with Order page as the home sends it next. */
const moved = (change: object): Shown => ({
  ...RUNNING,
  snapshot: {
    ...RUNNING.snapshot,
    chats: RUNNING.snapshot.chats.map((one) =>
      one.name === "Order page" ? { ...one, ...change } : one,
    ),
  },
});

/** A home whose conversation is `talk` now, and the pages it was asked for. */
function home(talk: readonly Entry[], most?: number) {
  const now = { talk };
  const asked: (PageOf | undefined)[] = [];
  const pages = pagesOf(() => now.talk, most);
  const conversation: Home["conversation"] = (chat, page) => {
    asked.push(page);
    return pages(chat, page);
  };
  return { now, asked, conversation };
}

describe("a chat's conversation", () => {
  it("says what you and purlis sent, what it ran and answered, its asks and its tasks, newest last", async () => {
    const { user } = phone(RUNNING);
    await openChat(user, /^Order page/);
    const all = await said();
    expect(all).toHaveLength(ORDER_TALK.length);
    expect(all[0]).toMatch(/^After payment, show a link.*You · 50m ago$/);
    expect(all[1]).toBe("grep -rn receipt src/order");
    expect(all[2]).toBe("npm test -- orderFailed, exit 1");
    expect(all[3]).toMatch(/^steward · 48m ago.*The order page has no receipt yet/);
    expect(all[6]).toMatch(/^purlis · 30m ago.*reported/);
    expect(all[8]).toMatch(/^Answered: Deny.*Push the branch to origin$/);
    expect(all[9]).toMatch(/^Waits for you.*Install @shop\/receipts/);
    expect(all.at(-1)).toMatch(/receipt number.*Sent 1m ago · waits for the chat$/);
  });

  it("says a message is not shown on a phone where the home withheld it, and why", async () => {
    const { user } = phone(RUNNING);
    await openChat(user, /^Order page/);
    const withheld = (await said())[7];
    expect(withheld).toMatch(/^Not shown on a phoneIt may hold a secret.*on your computer/);
  });

  it("leaves out an entry of a kind it does not know, and shows the rest", async () => {
    const later = { id: 9, at: NOW, kind: { painted: { colour: "blue" } } } as unknown as Entry;
    const { conversation } = home([...FOOTER_TALK, later]);
    const { user } = phone(SHOWN, { conversation });
    await openChat(user, /^Footer links/);
    expect(await said()).toHaveLength(FOOTER_TALK.length);
  });

  it("opens the ask that waits, and the task it started, from their entries", async () => {
    const { user } = phone(RUNNING);
    await openChat(user, /^Order page/);
    await messages();
    await user.click(screen.getByRole("button", { name: "Answer" }));
    await screen.findByRole("button", { name: "Allow once" });
    await user.click(screen.getByRole("button", { name: "Back to Order page" }));
    await messages();
    await user.click(screen.getByRole("row", { name: /^Task: Payment tests/ }));
    await screen.findByRole("heading", { level: 2, name: "Payment tests" });
  });

  it("reads older messages a page at a time, until the first", async () => {
    const { conversation, asked } = home(longTalk(4), 5);
    const { user } = phone(SHOWN, { conversation });
    await openChat(user, /^Footer links/);
    expect(await said()).toHaveLength(5);
    const earlier = () => screen.getByRole("button", { name: "Show earlier messages" });
    await user.click(earlier());
    await waitFor(async () => expect(await said()).toHaveLength(10));
    expect(asked.at(-1)).toEqual({ before: 8 });
    await user.click(earlier());
    await waitFor(async () => expect(await said()).toHaveLength(12));
    expect(asked.at(-1)).toEqual({ before: 3 });
    expect((await said())[0]).toMatch(/^Check page 1/);
    expect(screen.queryByRole("button", { name: "Show earlier messages" })).toBeNull();
  });

  it("keeps the messages it has when older ones can't be read, and says so", async () => {
    const pages = pagesOf(() => longTalk(4), 5);
    const conversation: Home["conversation"] = (chat, page) =>
      page !== undefined && "before" in page
        ? Promise.reject(new Error("lost"))
        : pages(chat, page);
    const { user } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    await user.click(await screen.findByRole("button", { name: "Show earlier messages" }));
    await screen.findByText(/^Earlier messages couldn't be read/);
    expect(await said()).toHaveLength(5);
  });

  it("reads what is new and how an open entry ended when the chat moves on", async () => {
    const first = ORDER_TALK.slice(-1);
    const { now, conversation } = home(first);
    const { user, show } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    expect((await said())[0]).toMatch(/waits for the chat$/);
    now.talk = [
      { ...first[0], kind: { sent: { text: "Add it", by: "phone", state: "delivered" } } },
      { id: 12, at: NOW, turn: 2, kind: { answered: { text: "Added." } } },
    ];
    show(moved({ turn: "t10" }));
    await screen.findByText("Added.");
    await waitFor(async () => expect((await said())[0]).toMatch(/You · 1m ago$/));
  });

  it("reads every page of what is new, however much came at once", async () => {
    const all = longTalk(6);
    const { now, conversation } = home(all.slice(0, 2), 5);
    const { user, show } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    expect(await said()).toHaveLength(2);
    now.talk = all;
    show(moved({ turn: "t10" }));
    await waitFor(async () => expect(await said()).toHaveLength(18));
  });

  it("reads what is new from time to time while the chat runs, and not once it has ended", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { now, asked, conversation } = home(FOOTER_TALK);
    const { user, show } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    await messages();
    now.talk = [...FOOTER_TALK, { id: 5, at: NOW, kind: { answered: { text: "One more." } } }];
    await act(() => vi.advanceTimersByTimeAsync(6_000));
    await screen.findByText("One more.");
    show(moved({ state: "ended", chat_state: "ended" }));
    await act(() => vi.advanceTimersByTimeAsync(1_000));
    const reads = asked.length;
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(asked).toHaveLength(reads);
  });

  it("reads what is new at most every second and a half, however often the chat is said to move", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { asked, conversation } = home(FOOTER_TALK);
    const { user, show } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    await messages();
    await act(() => vi.advanceTimersByTimeAsync(1_600));
    const reads = asked.length;
    for (let n = 1; n <= 5; n += 1) {
      show(moved({ last: NOW + n, line: `Line ${n}` }));
      await act(() => vi.advanceTimersByTimeAsync(50));
    }
    expect(asked).toHaveLength(reads + 1);
    // What moved meanwhile is read once the time has passed, all of it in one read.
    await act(() => vi.advanceTimersByTimeAsync(1_600));
    expect(asked).toHaveLength(reads + 2);
  });

  it("reads an entry still open again when the chat's turn moves, and not for a new line alone", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { asked, conversation } = home(ORDER_TALK.slice(-1));
    const newer = () => asked.filter((page) => page !== undefined);
    const { user, show } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    await messages();
    show(moved({ last: NOW + 1, line: "At work" }));
    await act(() => vi.advanceTimersByTimeAsync(1_600));
    expect(newer()).toEqual([{ after: 11 }]);
    show(moved({ last: NOW + 1, line: "At work", turn: "t10" }));
    await act(() => vi.advanceTimersByTimeAsync(1_600));
    expect(newer()).toEqual([{ after: 11 }, { after: 11 }, { after: 10 }]);
  });

  it.each(["Changes", "Screen"])(
    "reads nothing while %s is shown, and what is new on the way back",
    async (tab) => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
      const { now, asked, conversation } = home(FOOTER_TALK);
      // What the screen shows is beside the point here.
      const { user, show } = phone(RUNNING, { conversation, screen: () => () => undefined });
      await openChat(user, /^Order page/);
      await messages();
      await user.click(screen.getByRole("tab", { name: new RegExp(`^${tab}`) }));
      const reads = asked.length;
      now.talk = [...FOOTER_TALK, { id: 5, at: NOW, kind: { answered: { text: "One more." } } }];
      show(moved({ turn: "t10" }));
      await act(() => vi.advanceTimersByTimeAsync(20_000));
      expect(asked).toHaveLength(reads);
      await user.click(screen.getByRole("tab", { name: "Conversation" }));
      await screen.findByText("One more.");
    },
  );

  it.each<Read<Conversation>>([{ masked: false }, { masked: false, tooLarge: true }])(
    "does not ask again from time to time for a conversation the home keeps: %o",
    async (kept) => {
      vi.useFakeTimers({ shouldAdvanceTime: true });
      const conversation = vi.fn<Home["conversation"]>(() => Promise.resolve({ ...kept }));
      const { user, show } = phone(RUNNING, { conversation });
      await openChat(user, /^Order page/);
      await screen.findByText(/^The conversation (is too large|can't be shown)/);
      const reads = conversation.mock.calls.length;
      await act(() => vi.advanceTimersByTimeAsync(30_000));
      expect(conversation).toHaveBeenCalledTimes(reads);
      // The chat moved on, so it may be another answer.
      show(moved({ turn: "t10" }));
      await act(() => vi.advanceTimersByTimeAsync(2_000));
      expect(conversation).toHaveBeenCalledTimes(reads + 1);
    },
  );

  it("says a chat that ended has ended, with no Try again, where the home reads it no more", async () => {
    const conversation = () => Promise.reject(new Error("gone"));
    const { user } = phone(SHOWN, { conversation });
    await openChat(user, /^Footer links/);
    await screen.findByText("This chat has ended");
    expect(screen.getByText(/^A phone can read a chat only while it runs\./)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(screen.queryByText(/didn't answer/)).toBeNull();
  });

  it("keeps the messages it has once the chat ends, and says that it ended", async () => {
    const pages = pagesOf(() => longTalk(4), 5);
    const now = { isOver: false };
    const conversation: Home["conversation"] = (chat, page) =>
      now.isOver ? Promise.reject(new Error("gone")) : pages(chat, page);
    const { user, show } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    expect(await said()).toHaveLength(5);
    now.isOver = true;
    show(moved({ state: "ended", chat_state: "ended" }));
    await screen.findByText(
      /^This chat has ended, so its newest messages may be missing/,
      undefined,
      {
        timeout: 3_000,
      },
    );
    await user.click(screen.getByRole("button", { name: "Show earlier messages" }));
    await screen.findByText(/^Earlier messages can't be read now that this chat has ended/);
    expect(await said()).toHaveLength(5);
    expect(screen.queryByText(/didn't answer/)).toBeNull();
  });

  it("starts again with the chat's new run, and shows none of the one before", async () => {
    const { now, conversation } = home(FOOTER_TALK);
    const { user, show } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    expect(await said()).toHaveLength(4);
    now.talk = [{ id: 1, at: NOW, kind: { asked: { text: "Start over" } } }];
    show(moved({ run: "r5" }));
    await waitFor(async () => expect(await said()).toHaveLength(1));
    expect((await said())[0]).toMatch(/^Start over/);
  });

  it("keeps what it showed while the computer is not reached, and reads nothing then", async () => {
    const { asked, conversation } = home(FOOTER_TALK);
    const { user, show } = phone(RUNNING, { conversation });
    await openChat(user, /^Order page/);
    await messages();
    const reads = asked.length;
    show({ ...RUNNING, reached: false });
    expect(await said()).toHaveLength(4);
    expect(screen.getByText(/This is the chat as it last was/)).toBeInTheDocument();
    expect(asked).toHaveLength(reads);
  });

  it("keeps the words you were writing while you look at the screen", async () => {
    // What the screen shows is beside the point here.
    const { user } = phone(RUNNING, { screen: () => () => undefined });
    await openChat(user, /^Order page/);
    await user.type(await screen.findByRole("textbox", { name: "Message" }), "And the total");
    await user.click(screen.getByRole("tab", { name: "Screen" }));
    expect(screen.queryByRole("textbox", { name: "Message" })).toBeNull();
    await user.click(screen.getByRole("tab", { name: "Conversation" }));
    expect(screen.getByRole("textbox", { name: "Message" })).toHaveValue("And the total");
  });
});

describe("a finished chat's row in the Inbox", () => {
  const PLACEHOLDER = "Open the chat on your computer to read what it said.";
  const finished = (...chats: Finished[]): Shown => ({
    ...SHOWN,
    snapshot: { ...SHOWN.snapshot, finished: chats },
  });
  const inbox = (shown: Shown, conversation: Home["conversation"]) => {
    const held = sampleHome({ conversation });
    const draw = (now: Shown) => (
      <Phone shown={now} home={held} unlock={sampleUnlock} settleMs={0} />
    );
    const { rerender } = render(draw(shown));
    return (now: Shown) => rerender(draw(now));
  };
  const rows = () =>
    within(screen.getByRole("grid", { name: "Finished" }))
      .getAllByRole("row")
      .map((one) => one.getAttribute("aria-label"));

  it("says the first lines of what the chat said last, as plain words", async () => {
    inbox(finished({ chat: FOOTER, at: NOW - 60 }), home(FOOTER_TALK).conversation);
    await waitFor(() =>
      expect(rows()[0]).toMatch(
        /^Footer links: The footer links are fixed\. footer\.html pointed at the old contact page/,
      ),
    );
  });

  it("says to open it on the computer only where the read says so", async () => {
    const answers: Read<Conversation>[] = [{ masked: false }];
    const show = inbox(finished({ chat: FOOTER, at: NOW - 60 }), () =>
      Promise.resolve(
        answers.shift() ?? {
          masked: true,
          shown: { entries: [...FOOTER_TALK], from_start: true },
        },
      ),
    );
    expect(rows()[0]).not.toContain(PLACEHOLDER);
    await waitFor(() => expect(rows()[0]).toBe(`Footer links: ${PLACEHOLDER}`));
    // It finished again since: read again.
    show(finished({ chat: FOOTER, at: NOW - 5 }));
    await waitFor(() => expect(rows()[0]).toMatch(/The footer links are fixed/));
  });

  it("reads a row again later where its read was refused, less and less often", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const now = { isBusy: true };
    const pages = pagesOf(() => FOOTER_TALK);
    const conversation = vi.fn<Home["conversation"]>((chat, page) =>
      now.isBusy ? Promise.reject(new Error("busy")) : pages(chat, page),
    );
    inbox(finished({ chat: FOOTER, at: NOW - 60 }), conversation);
    await waitFor(() => expect(rows()[0]).toMatch(/couldn't be read/));
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(conversation.mock.calls.length).toBeGreaterThan(2);
    expect(conversation.mock.calls.length).toBeLessThan(7);
    now.isBusy = false;
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    expect(rows()[0]).toMatch(/The footer links are fixed/);
    const reads = conversation.mock.calls.length;
    await act(() => vi.advanceTimersByTimeAsync(120_000));
    expect(conversation).toHaveBeenCalledTimes(reads);
  });

  it("reads a row's words again where they can't be shown yet", async () => {
    vi.useFakeTimers();
    const answers: Read<Conversation>[] = [{ masked: false, waits: true }];
    const conversation = vi.fn<Home["conversation"]>(() =>
      Promise.resolve(
        answers.shift() ?? {
          masked: true,
          shown: { entries: [...FOOTER_TALK], from_start: true },
        },
      ),
    );
    inbox(finished({ chat: FOOTER, at: NOW - 60 }), conversation);
    await act(() => vi.advanceTimersByTimeAsync(0));
    expect(rows()[0]).not.toContain(PLACEHOLDER);

    await act(() => vi.advanceTimersByTimeAsync(60_000));

    expect(rows()[0]).toMatch(/The footer links are fixed/);
  });

  it("does not say an earlier turn's answer where the latest turn ended with none", async () => {
    const entries: Entry[] = [
      { id: 1, at: NOW - 90, turn: 1, kind: { asked: { text: "Fix the footer" } } },
      { id: 2, at: NOW - 80, turn: 1, kind: { withheld: {} } },
      { id: 3, at: NOW - 80, turn: 1, kind: { answered: { text: "The footer is fixed." } } },
      { id: 4, at: NOW - 70, turn: 2, kind: { asked: { text: "Now the header" } } },
      { id: 5, at: NOW - 60, turn: 2, kind: { ran: { line: "npm test", failed: true } } },
    ];
    const conversation = vi.fn<Home["conversation"]>(pagesOf(() => entries));
    // The home's own line is what the run said last, whichever turn that was in.
    const one = { chat: FOOTER, at: NOW - 60, says: "The footer is fixed." };
    inbox(finished(one), conversation);
    await waitFor(() => expect(rows()[0]).toBe("Footer links: Open the chat to see what it did."));
  });

  it("reads the top row first, whichever is told to be in sight first", async () => {
    const told: (() => void)[] = [];
    vi.stubGlobal(
      "IntersectionObserver",
      class {
        constructor(private readonly tell: IntersectionObserverCallback) {}
        observe() {
          const entry = { isIntersecting: true } as IntersectionObserverEntry;
          told.push(() => this.tell([entry], this as unknown as IntersectionObserver));
        }
        disconnect() {}
      },
    );
    try {
      const [one, two] = SHOWN.snapshot.chats;
      const conversation = vi.fn<Home["conversation"]>(() => new Promise(() => undefined));
      inbox(
        finished({ chat: one.chat, at: NOW - 9 }, { chat: two.chat, at: NOW - 60 }),
        conversation,
      );
      act(() => [...told].reverse().forEach((tell) => tell()));
      await waitFor(() => expect(conversation).toHaveBeenCalledTimes(1));
      expect(conversation).toHaveBeenCalledWith(one.chat);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("lists every row at once, and reads one chat at a time and each once", async () => {
    const [one, two] = SHOWN.snapshot.chats;
    const waits: ((read: Read<Conversation>) => void)[] = [];
    const conversation = vi.fn<Home["conversation"]>(
      () => new Promise((resolve) => waits.push(resolve)),
    );
    const shown = finished({ chat: one.chat, at: NOW - 9 }, { chat: two.chat, at: NOW - 60 });
    const show = inbox(shown, conversation);
    expect(rows()).toHaveLength(2);
    await waitFor(() => expect(conversation).toHaveBeenCalledTimes(1));
    const read: Read<Conversation> = {
      masked: true,
      shown: { entries: [...FOOTER_TALK], from_start: true },
    };
    await act(async () => waits[0](read));
    await waitFor(() => expect(conversation).toHaveBeenCalledTimes(2));
    await act(async () => waits[1](read));
    await waitFor(() => expect(rows()[1]).toMatch(/The footer links are fixed/));
    show({ ...shown, snapshot: { ...shown.snapshot, revision: 99 } });
    expect(conversation).toHaveBeenCalledTimes(2);
  });
});
